use std::collections::{HashMap, HashSet};
use std::time::Instant;

use chrono::{DateTime, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::model::{RecallHit, RecallResult, Route, RouteStats};
use crate::store::{scan_secrets, Store, StoreError};

/// Libraries at or below this active route count use the exact full-scan
/// path. Above it, recall prefilters with FTS5 BM25 plus dense candidates.
pub const HYBRID_MIN_ROUTES: usize = 32;

/// Build a quoted FTS5 MATCH query from tokenized terms.
/// Quoting every term makes punctuation safe; quotes are doubled per FTS5.
pub fn fts_match_query(query_tokens: &[String]) -> Option<String> {
    let mut seen = HashSet::new();
    let mut terms = vec![];
    for t in query_tokens {
        let clean = t.trim().to_lowercase();
        if clean.len() < 2 || !seen.insert(clean.clone()) {
            continue;
        }
        terms.push(format!("\"{}\"", clean.replace('"', "\"\"")));
        if terms.len() >= 16 {
            break;
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" OR "))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecallQuery {
    pub query: String,
    #[serde(default)]
    pub persona: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub budget_tokens: Option<usize>,
    #[serde(default)]
    pub limit: Option<usize>,
}

const STOP: &[&str] = &[
    "the", "and", "for", "with", "yang", "dan", "untuk", "dari", "pada", "dengan", "atau", "ini",
    "itu", "di", "ke", "saat", "cara", "how", "to", "a", "an", "of", "in", "on", "is", "it",
];

pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            cur.push(ch);
        } else if !cur.is_empty() {
            if cur.len() >= 2 && !STOP.contains(&cur.as_str()) {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 && !STOP.contains(&cur.as_str()) {
        out.push(cur);
    }
    out
}

pub fn token_estimate(text: &str) -> usize {
    (text.chars().count() / 4).max(1) + 16
}

pub fn route_text(r: &Route) -> String {
    format!(
        "{} {} {} {} {} {}",
        r.problem_sig,
        r.task_type,
        r.stack.join(" "),
        r.persona.join(" "),
        r.tool_version,
        r.body
    )
}

pub fn similarity(query_tokens: &[String], r: &Route) -> (f64, Vec<String>) {
    if query_tokens.is_empty() {
        return (0.0, vec![]);
    }
    let text = route_text(r).to_lowercase();
    let rt = tokenize(&text);
    let rset: HashSet<&String> = rt.iter().collect();
    let qset: HashSet<&String> = query_tokens.iter().collect();
    let inter: Vec<String> = qset
        .iter()
        .filter(|t| rset.contains(**t) || text.contains(t.as_str()))
        .map(|t| (*t).clone())
        .collect();
    let coverage = inter.len() as f64 / qset.len() as f64;
    let union = qset.len() + rset.len() - inter.len().min(qset.len());
    let jaccard = if union == 0 {
        0.0
    } else {
        inter.len() as f64 / union as f64
    };
    let mut sim = 0.65 * coverage + 0.35 * jaccard;
    let q_lower = query_tokens.join(" ");
    if !r.problem_sig.is_empty() {
        let sig = r.problem_sig.to_lowercase();
        if sig.contains(&q_lower) || q_lower.contains(&sig) {
            sim = (sim + 0.25).min(1.0);
        }
    }
    (sim, inter)
}

fn freshness(r: &Route, last_success: Option<&str>) -> f64 {
    let ts = last_success.unwrap_or(&r.updated_at);
    let parsed = DateTime::parse_from_rfc3339(ts).map(|d| d.with_timezone(&Utc));
    match parsed {
        Ok(dt) => {
            let days = (Utc::now() - dt).num_seconds().max(0) as f64 / 86400.0;
            (-days / 90.0).exp()
        }
        Err(_) => 0.5,
    }
}

pub fn score_route_with_stats(r: &Route, sim: f64, stats: Option<&RouteStats>) -> (f64, f64, f64) {
    let ok = stats.map(|s| s.ok).unwrap_or(0) as f64;
    let fail = stats.map(|s| s.fail).unwrap_or(0) as f64;
    let success = (ok + 1.0) / (ok + fail + 2.0);
    let last = stats.and_then(|s| s.last_success_at.as_deref());
    let fresh = freshness(r, last);
    let status_mult = match r.status.as_str() {
        "verified" => 1.0,
        "testing" => 0.65,
        "draft" => 0.4,
        "stale" => 0.2,
        _ => 0.0,
    };
    let pin = if r.pinned { 1.35 } else { 1.0 };
    let score = sim * success * fresh * status_mult * pin;
    (score, success, fresh)
}

/// Compatibility wrapper: scores one route with a single aggregate stats query.
pub fn score_route(store: &Store, r: &Route, sim: f64) -> Result<(f64, f64, f64), StoreError> {
    let stats = store.outcome_stats()?;
    Ok(score_route_with_stats(r, sim, stats.get(&r.id)))
}

impl Store {
    /// Prefilter candidates for a non-empty query on a large-enough library.
    /// Returns `None` when recall should fall back to the exact full scan.
    fn hybrid_candidates(
        &self,
        fts_query: &str,
        qvec: &[f32],
        embeddings: &HashMap<String, Vec<f32>>,
        limit: usize,
    ) -> Option<Vec<String>> {
        let fts_limit = (limit.saturating_mul(8)).clamp(64, 2000) as i64;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id FROM routes_fts WHERE routes_fts MATCH ?1
                 ORDER BY bm25(routes_fts) LIMIT ?2",
            )
            .ok()?;
        let rows = stmt
            .query_map(params![fts_query, fts_limit], |row| row.get::<_, String>(0))
            .ok()?;
        let mut ids: Vec<String> = vec![];
        let mut seen: HashSet<String> = HashSet::new();
        for row in rows.flatten() {
            if seen.insert(row.clone()) {
                ids.push(row);
            }
        }
        if ids.is_empty() {
            return None;
        }
        // Dense top-k: guards recall against lexical misses (typos, synonyms,
        // substring-only matches) while staying bounded.
        let dense_limit = limit.saturating_mul(4).clamp(32, 500);
        let mut dense: Vec<(f64, &String)> = embeddings
            .iter()
            .map(|(id, v)| (crate::embedding::cosine(qvec, v), id))
            .filter(|(c, _)| *c > 0.0)
            .collect();
        dense.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, id) in dense.into_iter().take(dense_limit) {
            if seen.insert(id.clone()) {
                ids.push(id.clone());
            }
        }
        Some(ids)
    }

    pub fn recall(&self, q: &RecallQuery) -> Result<RecallResult, StoreError> {
        let started = Instant::now();
        let query_tokens = tokenize(&q.query);
        let empty_query = q.query.trim().is_empty();
        let qvec = crate::embedding::embed_text(&q.query);
        let budget = q.budget_tokens.unwrap_or(16000).max(200);
        let limit = q.limit.unwrap_or(20).max(1);
        // Baseline for savings: what loading every active route in the library would cost.
        let baseline_tokens = self.baseline_tokens()?;

        let active_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM routes WHERE COALESCE(status,'') != 'archived'",
            [],
            |r| r.get(0),
        )?;
        let fts_query = if empty_query {
            None
        } else {
            fts_match_query(&query_tokens)
        };

        let embeddings = self.embeddings()?;
        let mut prefilter_candidates: Option<usize> = None;
        let routes: Vec<Route> = if active_count as usize > HYBRID_MIN_ROUTES {
            if let Some(mq) = fts_query {
                if let Some(ids) = self.hybrid_candidates(&mq, &qvec, &embeddings, limit) {
                    prefilter_candidates = Some(ids.len());
                    self.routes_by_ids(&ids)?
                } else {
                    self.list_routes()?
                }
            } else {
                self.list_routes()?
            }
        } else {
            self.list_routes()?
        };
        let stats = self.outcome_stats()?;

        let mut candidates = 0usize;
        let mut hits: Vec<RecallHit> = vec![];
        for r in routes {
            if r.status == "archived" {
                continue;
            }
            if let Some(p) = &q.persona {
                if !p.is_empty() && !r.persona.is_empty() && !r.persona.iter().any(|x| x == p) {
                    continue;
                }
            }
            if let Some(s) = &q.scope {
                if !s.is_empty() && s != "all" && r.scope != *s {
                    continue;
                }
            }
            let (lex, matched) = similarity(&query_tokens, &r);
            let cos = embeddings
                .get(&r.id)
                .map(|v| crate::embedding::cosine(&qvec, v).max(0.0))
                .unwrap_or(0.0);
            let sim = if empty_query {
                1.0
            } else {
                (0.75 * lex + 0.25 * cos).min(1.0)
            };
            if !empty_query && sim <= 0.02 && matched.is_empty() {
                continue;
            }
            candidates += 1;
            let (score, success, fresh) = score_route_with_stats(&r, sim, stats.get(&r.id));
            let tokens = token_estimate(&route_text(&r));
            let mut route = r;
            route.score = score;
            hits.push(RecallHit {
                route,
                similarity: sim,
                success_rate: success,
                freshness: fresh,
                score,
                tokens,
                matched,
            });
        }
        hits.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        hits.truncate(limit);
        let mut used = 0usize;
        let mut packed = vec![];
        for h in hits {
            if used + h.tokens > budget && !packed.is_empty() {
                break;
            }
            used += h.tokens;
            packed.push(h);
        }
        let top_route = packed.first().map(|h| h.route.id.clone());
        let result = RecallResult {
            query: q.query.clone(),
            budget_tokens: budget,
            tokens_used: used,
            hits: packed,
        };

        // Local telemetry for the Impact dashboard. Never let logging break recall.
        let latency_us = started.elapsed().as_micros().min(i64::MAX as u128) as i64;
        let log_query = if scan_secrets(&q.query).is_some() {
            "[redacted]".to_string()
        } else {
            q.query.chars().take(240).collect::<String>()
        };
        let _ = self.conn.execute(
            "INSERT INTO recall_log(query, persona, tokens_used, budget_tokens, hits, candidates, baseline_tokens, latency_us, prefilter_candidates, top_route, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                log_query,
                q.persona.as_deref(),
                result.tokens_used as i64,
                result.budget_tokens as i64,
                result.hits.len() as i64,
                candidates as i64,
                baseline_tokens as i64,
                latency_us,
                prefilter_candidates.map(|n| n as i64),
                top_route,
                Utc::now().to_rfc3339(),
            ],
        );

        Ok(result)
    }
}
