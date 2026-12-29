use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::model::KnowledgePath;
use crate::recall::tokenize;
use crate::store::{Store, StoreError};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactCluster {
    pub key: String,
    pub task_type: String,
    pub stack: Vec<String>,
    pub route_ids: Vec<String>,
    pub canonical: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactEstimate {
    pub verified_routes: usize,
    pub draft_routes: usize,
    pub clusters: Vec<CompactCluster>,
    pub stale_ids: Vec<String>,
    pub estimated_tokens_saved: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactApply {
    pub paths_created: Vec<KnowledgePath>,
    pub archived_ids: Vec<String>,
    pub stale_archived_ids: Vec<String>,
}

fn cluster_key(task_type: &str, stack: &[String]) -> String {
    let mut s: Vec<String> = stack.iter().map(|x| x.to_lowercase()).collect();
    s.sort();
    s.dedup();
    format!("{}::{}", task_type.to_lowercase(), s.join("+"))
}

impl Store {
    pub fn compact_estimate(&self) -> Result<CompactEstimate, StoreError> {
        let routes = self.list_routes()?;
        let verified: Vec<_> = routes
            .iter()
            .filter(|r| r.status == "verified")
            .cloned()
            .collect();
        let drafts: Vec<_> = routes
            .iter()
            .filter(|r| r.status == "draft")
            .cloned()
            .collect();
        let mut groups: BTreeMap<String, Vec<crate::model::Route>> = BTreeMap::new();
        for r in &verified {
            groups
                .entry(cluster_key(&r.task_type, &r.stack))
                .or_default()
                .push(r.clone());
        }
        let mut clusters = vec![];
        let mut estimated_tokens_saved = 0usize;
        for (key, group) in groups {
            if group.len() < 2 {
                continue;
            }
            let mut best = group[0].clone();
            let mut best_score = 0i64;
            for r in &group {
                let (ok, fail) = self.outcome_counts(&r.id)?;
                let sc = (ok as i64 - fail as i64) * 1000 + tokenize(&r.body).len() as i64;
                if sc > best_score || (sc == best_score && r.updated_at > best.updated_at) {
                    best = r.clone();
                    best_score = sc;
                }
            }
            let total: usize = group
                .iter()
                .map(|r| (r.body.chars().count() / 4).max(1))
                .sum();
            let canon_tokens = (best.body.chars().count() / 4).max(1);
            estimated_tokens_saved += total.saturating_sub(canon_tokens + 40);
            clusters.push(CompactCluster {
                key,
                task_type: best.task_type.clone(),
                stack: best.stack.clone(),
                route_ids: group.iter().map(|r| r.id.clone()).collect(),
                canonical: best.id.clone(),
                reason: format!("{} verified routes share task_type + stack", group.len()),
            });
        }
        let mut stale_ids = vec![];
        for r in &routes {
            if r.status != "draft" {
                continue;
            }
            if let Ok(dt) = DateTime::parse_from_rfc3339(&r.updated_at) {
                let days = (Utc::now() - dt.with_timezone(&Utc)).num_days();
                if days > 30 {
                    stale_ids.push(r.id.clone());
                }
            }
        }
        Ok(CompactEstimate {
            verified_routes: verified.len(),
            draft_routes: drafts.len(),
            clusters,
            stale_ids,
            estimated_tokens_saved,
        })
    }

    pub fn compact_apply(&self) -> Result<CompactApply, StoreError> {
        let est = self.compact_estimate()?;
        let mut paths_created = vec![];
        let mut archived_ids = vec![];
        let ts = Store::now_string();
        for c in &est.clusters {
            let canonical = match self.get_route(&c.canonical)? {
                Some(r) => r,
                None => continue,
            };
            let pid = Store::new_path_id();
            let mut body = format!(
                "# {}\n\nTask type: `{}` · Stack: `{}`\n\nKnowledge path dari {} rute terverifikasi. Rute kanonik: `{}`.\n\n",
                canonical.problem_sig,
                c.task_type,
                c.stack.join(", "),
                c.route_ids.len(),
                canonical.id
            );
            for rid in &c.route_ids {
                if rid == &canonical.id {
                    continue;
                }
                if let Some(r) = self.get_route(rid)? {
                    body.push_str(&format!(
                        "## Dari `{}` — {}\n\n{}\n\n",
                        r.id,
                        r.problem_sig,
                        r.body.trim()
                    ));
                }
            }
            body.push_str(&format!(
                "## Kanonik `{}`\n\n{}\n",
                canonical.id,
                canonical.body.trim()
            ));
            let path = KnowledgePath {
                id: pid.clone(),
                title: canonical.problem_sig.clone(),
                task_type: c.task_type.clone(),
                stack: c.stack.clone(),
                route_ids: c.route_ids.clone(),
                version: 1,
                created_at: ts.clone(),
                body,
            };
            self.save_path(&path)?;
            for rid in &c.route_ids {
                if rid == &canonical.id {
                    continue;
                }
                if let Some(mut r) = self.get_route(rid)? {
                    r.merged_into = Some(canonical.id.clone());
                    r.status = "archived".into();
                    r.updated_at = ts.clone();
                    self.save_route(&r)?;
                    self.conn.execute(
                        "INSERT INTO route_events(route_id, kind, persona, evidence, created_at) VALUES(?1,'archive',NULL,?2,?3)",
                        rusqlite::params![rid, format!("compacted into path {pid} (canonical {})", canonical.id), ts],
                    )?;
                    archived_ids.push(rid.clone());
                }
            }
            paths_created.push(path);
        }
        let mut stale_archived_ids = vec![];
        for rid in &est.stale_ids {
            if let Some(mut r) = self.get_route(rid)? {
                if r.status != "draft" {
                    continue;
                }
                r.status = "archived".into();
                r.updated_at = ts.clone();
                self.save_route(&r)?;
                self.conn.execute(
                    "INSERT INTO route_events(route_id, kind, persona, evidence, created_at) VALUES(?1,'archive',NULL,?2,?3)",
                    rusqlite::params![rid, "stale draft archived by deterministic compaction", ts],
                )?;
                stale_archived_ids.push(rid.clone());
            }
        }
        Ok(CompactApply {
            paths_created,
            archived_ids,
            stale_archived_ids,
        })
    }
}
