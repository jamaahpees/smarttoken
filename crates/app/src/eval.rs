use serde::{Deserialize, Serialize};
use serde_json::json;
use smarttoken_core::{RecallQuery, Store};

#[derive(Debug, Deserialize)]
pub struct GoldenCase {
    pub query: String,
    #[serde(default)]
    pub persona: Option<String>,
    #[serde(default)]
    pub expect_any: Vec<String>,
    #[serde(default = "default_k")]
    pub k: usize,
}

fn default_k() -> usize {
    3
}

#[derive(Debug, Serialize)]
pub struct CaseResult {
    pub query: String,
    pub passed: bool,
    pub precision_at_k: f64,
    pub tokens_used: usize,
    pub top_ids: Vec<String>,
}

pub fn run_eval(store: &Store, cases: &[GoldenCase]) -> Result<serde_json::Value, String> {
    let mut results = vec![];
    let mut passed = 0usize;
    let mut precision_sum = 0f64;
    let mut tokens_sum = 0usize;
    for c in cases {
        let res = store
            .recall(&RecallQuery {
                query: c.query.clone(),
                persona: c.persona.clone(),
                scope: None,
                budget_tokens: Some(16000),
                limit: Some(c.k.max(1)),
            })
            .map_err(|e| e.to_string())?;
        let top = &res.hits;
        let mut matches = 0usize;
        for h in top {
            let text = format!(
                "{} {} {}",
                h.route.problem_sig,
                h.route.body,
                h.route.stack.join(" ")
            )
            .to_lowercase();
            if c.expect_any.is_empty()
                || c.expect_any
                    .iter()
                    .any(|e| text.contains(&e.to_lowercase()))
            {
                matches += 1;
            }
        }
        let denom = if top.is_empty() {
            1.0
        } else {
            top.len() as f64
        };
        let precision = matches as f64 / denom;
        let ok = matches > 0;
        if ok {
            passed += 1;
        }
        precision_sum += precision;
        tokens_sum += res.tokens_used;
        results.push(CaseResult {
            query: c.query.clone(),
            passed: ok,
            precision_at_k: precision,
            tokens_used: res.tokens_used,
            top_ids: top.iter().map(|h| h.route.id.clone()).collect(),
        });
    }
    let n = cases.len().max(1) as f64;
    let est = store.compact_estimate().map_err(|e| e.to_string())?;
    let routes = store.list_routes().map_err(|e| e.to_string())?;
    let mut evidence_loss = 0usize;
    for r in &routes {
        if r.status == "archived" {
            let ev = store.events_for(&r.id).map_err(|e| e.to_string())?;
            if ev.is_empty() {
                evidence_loss += 1;
            }
        }
    }
    Ok(json!({
        "cases": cases.len(),
        "passed": passed,
        "pass_rate": passed as f64 / n,
        "mean_precision_at_k": precision_sum / n,
        "mean_tokens_used": tokens_sum as f64 / n,
        "compact_clusters": est.clusters.len(),
        "compact_estimated_tokens_saved": est.estimated_tokens_saved,
        "evidence_loss": evidence_loss,
        "results": results,
    }))
}
