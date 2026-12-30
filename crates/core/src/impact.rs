use crate::model::{DailyImpact, ImpactReport, RecallLog};
use crate::recall::{route_text, token_estimate};
use crate::store::{Store, StoreError};

/// Conservative LLM prefill rate used only for the "estimated read time" figures.
/// Recall latency itself is measured; this constant is never presented as measured.
pub const ASSUMED_TOKENS_PER_SEC: f64 = 1000.0;
const RECENT_LIMIT: i64 = 24;

fn safe_div(a: f64, b: f64) -> f64 {
    if b > 0.0 && b.is_finite() && a.is_finite() {
        a / b
    } else {
        0.0
    }
}

fn percentile_ms(sorted: &[i64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((pct / 100.0) * (sorted.len() - 1) as f64).round() as usize;
    sorted[idx.min(sorted.len() - 1)] as f64 / 1000.0
}

impl Store {
    /// Aggregate local recall telemetry and library shape for the Impact view.
    ///
    /// Savings compare tokens returned by recall with loading every active route
    /// (same token estimator), counted only for recalls that returned at least one hit.
    pub fn impact(&self) -> Result<ImpactReport, StoreError> {
        let routes = self.list_routes()?;
        let paths = self.list_paths()?;
        let active_routes = routes.iter().filter(|r| r.status != "archived").count();
        let verified_routes = routes.iter().filter(|r| r.status == "verified").count();
        let library_tokens: usize = routes
            .iter()
            .filter(|r| r.status != "archived")
            .map(|r| token_estimate(&route_text(r)))
            .sum();

        let mut stmt = self
            .conn
            .prepare("SELECT tokens_used, baseline_tokens, hits, latency_us FROM recall_log")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?;

        let mut recalls = 0usize;
        let mut hit_recalls = 0usize;
        let mut tokens_used = 0usize;
        let mut baseline_tokens = 0usize;
        let mut tokens_saved = 0usize;
        let mut hits_sum = 0usize;
        let mut latencies: Vec<i64> = vec![];
        for row in rows {
            let (used, base, hits, latency_us) = row?;
            let used = used.max(0) as usize;
            let base = base.max(0) as usize;
            let hits = hits.max(0) as usize;
            recalls += 1;
            hits_sum += hits;
            tokens_used += used;
            latencies.push(latency_us);
            if hits > 0 {
                hit_recalls += 1;
                baseline_tokens += base;
                tokens_saved += base.saturating_sub(used);
            }
        }
        latencies.sort_unstable();

        let latency_ms_sum: f64 = latencies.iter().map(|v| *v as f64 / 1000.0).sum();
        let avg_latency_ms = safe_div(latency_ms_sum, recalls as f64);
        let p50_latency_ms = percentile_ms(&latencies, 50.0);
        let p95_latency_ms = percentile_ms(&latencies, 95.0);

        let est_read_ms_baseline = baseline_tokens as f64 / ASSUMED_TOKENS_PER_SEC * 1000.0;
        let est_read_ms_recall = latency_ms_sum;
        let est_read_ms_saved = (est_read_ms_baseline - est_read_ms_recall).max(0.0);
        let est_speedup_x = safe_div(est_read_ms_baseline, est_read_ms_recall);

        let mut daily = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT substr(created_at,1,10) AS day,
                        COUNT(*),
                        COALESCE(SUM(CASE WHEN hits > 0 THEN tokens_used ELSE 0 END),0),
                        COALESCE(SUM(CASE WHEN hits > 0 THEN baseline_tokens ELSE 0 END),0),
                        COALESCE(SUM(CASE WHEN hits > 0 AND baseline_tokens > tokens_used
                                          THEN baseline_tokens - tokens_used ELSE 0 END),0),
                        COALESCE(AVG(latency_us),0),
                        COALESCE(AVG(hits),0)
                 FROM recall_log
                 GROUP BY day
                 ORDER BY day",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(DailyImpact {
                    day: row.get(0)?,
                    recalls: row.get::<_, i64>(1)?.max(0) as usize,
                    tokens_used: row.get::<_, i64>(2)?.max(0) as usize,
                    baseline_tokens: row.get::<_, i64>(3)?.max(0) as usize,
                    tokens_saved: row.get::<_, i64>(4)?.max(0) as usize,
                    avg_latency_ms: row.get::<_, f64>(5)? / 1000.0,
                    avg_hits: row.get(6)?,
                })
            })?;
            for row in rows {
                daily.push(row?);
            }
        }

        let mut recent = vec![];
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, query, persona, tokens_used, budget_tokens, hits, candidates,
                        baseline_tokens, latency_us, created_at
                 FROM (
                   SELECT id, query, persona, tokens_used, budget_tokens, hits, candidates,
                          baseline_tokens, latency_us, created_at
                   FROM recall_log ORDER BY id DESC LIMIT ?1
                 )
                 ORDER BY id ASC",
            )?;
            let rows = stmt.query_map([RECENT_LIMIT], |row| {
                Ok(RecallLog {
                    id: row.get(0)?,
                    query: row.get(1)?,
                    persona: row.get(2)?,
                    tokens_used: row.get::<_, i64>(3)?.max(0) as usize,
                    budget_tokens: row.get::<_, i64>(4)?.max(0) as usize,
                    hits: row.get::<_, i64>(5)?.max(0) as usize,
                    candidates: row.get::<_, i64>(6)?.max(0) as usize,
                    baseline_tokens: row.get::<_, i64>(7)?.max(0) as usize,
                    latency_us: row.get(8)?,
                    created_at: row.get(9)?,
                })
            })?;
            for row in rows {
                recent.push(row?);
            }
        }

        Ok(ImpactReport {
            routes: routes.len(),
            active_routes,
            verified_routes,
            paths: paths.len(),
            library_tokens,
            recalls,
            hit_recalls,
            tokens_used,
            baseline_tokens,
            tokens_saved,
            savings_pct: safe_div(tokens_saved as f64 * 100.0, baseline_tokens as f64),
            context_reduction_x: safe_div(baseline_tokens as f64, tokens_used as f64),
            avg_tokens_used: safe_div(tokens_used as f64, recalls as f64),
            avg_baseline_tokens: safe_div(baseline_tokens as f64, hit_recalls as f64),
            avg_hits: safe_div(hits_sum as f64, recalls as f64),
            avg_latency_ms,
            p50_latency_ms,
            p95_latency_ms,
            est_read_ms_saved,
            est_read_ms_baseline,
            est_read_ms_recall,
            est_speedup_x,
            assumed_tokens_per_sec: ASSUMED_TOKENS_PER_SEC as u32,
            daily,
            recent,
        })
    }
}
