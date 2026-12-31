use std::collections::HashSet;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use smarttoken_core::impact::percentile_f64;
use smarttoken_core::{EvalRunRecord, RecallHit, RecallQuery, RouteDraft, Store};

/// Number of independent trials assumed when extrapolating pass^k from a
/// single eval pass over the golden cases (ECC eval-harness style).
pub const PASS_K_TRIALS: u32 = 3;
/// Deterministic metric comparison tolerance for the regression gate.
pub const DEFAULT_GATE_TOLERANCE: f64 = 1e-9;
/// Number of synthetic golden cases generated for `eval --synthetic`.
const SYNTHETIC_CASES: usize = 20;

#[derive(Debug, Clone, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseResult {
    pub query: String,
    pub passed: bool,
    pub precision_at_k: f64,
    pub recall_at_k: f64,
    pub reciprocal_rank: f64,
    pub latency_ms: f64,
    pub tokens_used: usize,
    pub top_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalReport {
    pub cases: usize,
    pub passed: usize,
    pub pass_rate: f64,
    pub mean_precision_at_k: f64,
    pub mean_recall_at_k: f64,
    pub mrr: f64,
    pub pass_at_k: f64,
    pub pass_pow_k: f64,
    pub pass_k_trials: u32,
    pub mean_tokens_used: f64,
    pub latency_avg_ms: f64,
    pub latency_p50_ms: f64,
    pub latency_p95_ms: f64,
    pub compact_clusters: usize,
    pub compact_estimated_tokens_saved: usize,
    pub evidence_loss: usize,
    pub results: Vec<CaseResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateCheck {
    pub metric: String,
    pub baseline: f64,
    pub current: f64,
    pub delta: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateResult {
    pub passed: bool,
    pub tolerance: f64,
    pub detail: String,
    pub checks: Vec<GateCheck>,
}

fn hit_text(hit: &RecallHit) -> String {
    format!(
        "{} {} {}",
        hit.route.problem_sig,
        hit.route.body,
        hit.route.stack.join(" ")
    )
    .to_lowercase()
}

fn hit_matches(expect_lower: &[String], text_lower: &str) -> bool {
    expect_lower.is_empty() || expect_lower.iter().any(|e| text_lower.contains(e))
}

/// Run retrieval over golden cases and compute ranking/latency metrics.
/// Does not write telemetry; callers record the returned summary if desired.
pub fn evaluate(store: &Store, cases: &[GoldenCase]) -> Result<EvalReport, String> {
    let mut results = Vec::with_capacity(cases.len());
    let mut passed = 0usize;
    let mut precision_sum = 0f64;
    let mut recall_sum = 0f64;
    let mut mrr_sum = 0f64;
    let mut tokens_sum = 0usize;
    let mut latencies: Vec<f64> = Vec::with_capacity(cases.len());

    for c in cases {
        let expect_lower: Vec<String> = c.expect_any.iter().map(|e| e.to_lowercase()).collect();
        let started = Instant::now();
        let res = store
            .recall(&RecallQuery {
                query: c.query.clone(),
                persona: c.persona.clone(),
                scope: None,
                budget_tokens: Some(16000),
                limit: Some(c.k.max(1)),
            })
            .map_err(|e| e.to_string())?;
        let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
        latencies.push(latency_ms);

        let top = &res.hits;
        let mut matches = 0usize;
        let mut found: HashSet<String> = HashSet::new();
        let mut first_rank: Option<usize> = None;
        for (idx, h) in top.iter().enumerate() {
            let text = hit_text(h);
            let matched = hit_matches(&expect_lower, &text);
            if matched {
                matches += 1;
                if first_rank.is_none() {
                    first_rank = Some(idx + 1);
                }
            }
            for e in &expect_lower {
                if text.contains(e.as_str()) {
                    found.insert(e.clone());
                }
            }
        }
        let denom = if top.is_empty() {
            1.0
        } else {
            top.len() as f64
        };
        let precision = matches as f64 / denom;
        let recall = if expect_lower.is_empty() {
            if top.is_empty() {
                0.0
            } else {
                1.0
            }
        } else {
            found.len() as f64 / expect_lower.len() as f64
        };
        let reciprocal_rank = first_rank.map(|r| 1.0 / r as f64).unwrap_or(0.0);
        let ok = matches > 0;
        if ok {
            passed += 1;
        }
        precision_sum += precision;
        recall_sum += recall;
        mrr_sum += reciprocal_rank;
        tokens_sum += res.tokens_used;
        results.push(CaseResult {
            query: c.query.clone(),
            passed: ok,
            precision_at_k: precision,
            recall_at_k: recall,
            reciprocal_rank,
            latency_ms,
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
    let pass_at_k = passed as f64 / n;
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let latency_avg_ms = latencies.iter().sum::<f64>() / n;
    let latency_p50_ms = percentile_f64(&latencies, 50.0);
    let latency_p95_ms = percentile_f64(&latencies, 95.0);

    Ok(EvalReport {
        cases: cases.len(),
        passed,
        pass_rate: pass_at_k,
        mean_precision_at_k: precision_sum / n,
        mean_recall_at_k: recall_sum / n,
        mrr: mrr_sum / n,
        pass_at_k,
        pass_pow_k: pass_at_k.powi(PASS_K_TRIALS as i32),
        pass_k_trials: PASS_K_TRIALS,
        mean_tokens_used: tokens_sum as f64 / n,
        latency_avg_ms,
        latency_p50_ms,
        latency_p95_ms,
        compact_clusters: est.clusters.len(),
        compact_estimated_tokens_saved: est.estimated_tokens_saved,
        evidence_loss,
        results,
    })
}

/// Compare current eval metrics against a stored baseline report JSON.
/// Any drop beyond `tolerance` on a ranked-quality metric fails the gate.
/// Latency is reported but not gated because timing is machine-dependent.
pub fn check_gate(report: &EvalReport, baseline: &Value, tolerance: f64) -> GateResult {
    let current = [
        ("mean_precision_at_k", report.mean_precision_at_k),
        ("mean_recall_at_k", report.mean_recall_at_k),
        ("mrr", report.mrr),
        ("pass_at_k", report.pass_at_k),
        ("pass_pow_k", report.pass_pow_k),
    ];
    let mut checks = vec![];
    for (metric, cur) in current {
        if let Some(base) = baseline.get(metric).and_then(|v| v.as_f64()) {
            if !base.is_finite() || !cur.is_finite() {
                continue;
            }
            let passed = cur + tolerance >= base;
            checks.push(GateCheck {
                metric: metric.to_string(),
                baseline: base,
                current: cur,
                delta: cur - base,
                passed,
            });
        }
    }
    let failed: Vec<String> = checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| {
            format!(
                "{} dropped {:.6} -> {:.6} (delta {:.6})",
                c.metric, c.baseline, c.current, c.delta
            )
        })
        .collect();
    let passed = !checks.is_empty() && failed.is_empty();
    let detail = if checks.is_empty() {
        "baseline has no comparable eval metrics".to_string()
    } else if passed {
        format!(
            "all {} ranked-quality metrics meet or exceed baseline",
            checks.len()
        )
    } else {
        failed.join("; ")
    };
    GateResult {
        passed,
        tolerance,
        detail,
        checks,
    }
}

pub fn to_record(report: &EvalReport, gate_passed: bool) -> EvalRunRecord {
    EvalRunRecord {
        cases: report.cases,
        passed: report.passed,
        pass_rate: report.pass_rate,
        mean_precision_at_k: report.mean_precision_at_k,
        mean_recall_at_k: report.mean_recall_at_k,
        mrr: report.mrr,
        pass_at_k: report.pass_at_k,
        pass_pow_k: report.pass_pow_k,
        latency_p50_ms: report.latency_p50_ms,
        latency_p95_ms: report.latency_p95_ms,
        gate_passed,
    }
}

/// Deterministic synthetic route library and matching golden cases for
/// benchmarking eval latency and retrieval at 100/1k/10k routes.
pub fn synthetic_library(n: usize) -> (Vec<RouteDraft>, Vec<GoldenCase>) {
    let n = n.max(1);
    let topics = [
        "cors", "sqlite", "vite", "cargo", "mcp", "recall", "memory", "stale", "merge", "cache",
    ];
    let mut drafts = Vec::with_capacity(n);
    for i in 0..n {
        let topic = topics[i % topics.len()];
        let kw = format!("kw{i:06}");
        drafts.push(RouteDraft {
            problem_sig: format!("{kw} {topic} failure during build step {i}"),
            task_type: "bugfix".into(),
            stack: vec![topic.into()],
            tool_version: "synthetic-1".into(),
            persona: vec!["coder".into()],
            scope: "project".into(),
            source: "synthetic".into(),
            verify_cmd: "cargo test".into(),
            body: format!(
                "## Langkah\n1. Inspect {topic} configuration for {kw}\n2. Rerun verification step {i}\n"
            ),
        });
    }
    let case_count = SYNTHETIC_CASES.min(n);
    let mut cases = Vec::with_capacity(case_count);
    let stride = (n / case_count).max(1);
    for j in 0..case_count {
        let i = (j * stride) % n;
        let topic = topics[i % topics.len()];
        let kw = format!("kw{i:06}");
        cases.push(GoldenCase {
            query: format!("{kw} {topic} failure"),
            persona: Some("coder".into()),
            expect_any: vec![kw],
            k: 3,
        });
    }
    (drafts, cases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_root(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("smarttoken-eval-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn seed(store: &Store) {
        let drafts = vec![
            RouteDraft {
                problem_sig: "CORS preflight fails in Express".into(),
                stack: vec!["node".into(), "express".into()],
                persona: vec!["coder".into()],
                scope: "project".into(),
                body: "verify cors preflight with curl".into(),
                ..RouteDraft {
                    problem_sig: String::new(),
                    task_type: String::new(),
                    stack: vec![],
                    tool_version: String::new(),
                    persona: vec![],
                    scope: String::new(),
                    source: String::new(),
                    verify_cmd: String::new(),
                    body: String::new(),
                }
            },
            RouteDraft {
                problem_sig: "SQLite database is locked".into(),
                stack: vec!["sqlite".into()],
                persona: vec!["debugger".into()],
                scope: "project".into(),
                body: "switch to WAL and set busy_timeout".into(),
                ..RouteDraft {
                    problem_sig: String::new(),
                    task_type: String::new(),
                    stack: vec![],
                    tool_version: String::new(),
                    persona: vec![],
                    scope: String::new(),
                    source: String::new(),
                    verify_cmd: String::new(),
                    body: String::new(),
                }
            },
        ];
        for mut d in drafts {
            d.source = "test".into();
            store.add_route(d).unwrap();
        }
    }

    #[test]
    fn eval_reports_all_required_metrics() {
        let root = tmp_root("metrics");
        let store = Store::open(&root).unwrap();
        seed(&store);
        let cases = vec![
            GoldenCase {
                query: "cors preflight express".into(),
                persona: Some("coder".into()),
                expect_any: vec!["cors".into(), "preflight".into()],
                k: 3,
            },
            GoldenCase {
                query: "sqlite database locked".into(),
                persona: Some("debugger".into()),
                expect_any: vec!["sqlite".into()],
                k: 3,
            },
        ];
        let report = evaluate(&store, &cases).unwrap();
        assert_eq!(report.cases, 2);
        assert_eq!(report.passed, 2);
        assert!((report.pass_at_k - 1.0).abs() < 1e-9);
        assert!((report.pass_pow_k - 1.0).abs() < 1e-9);
        assert!(report.mean_precision_at_k > 0.3);
        assert!(report.mean_recall_at_k > 0.8);
        assert!(report.mrr > 0.8);
        assert!(report.latency_p50_ms >= 0.0);
        assert!(report.latency_p95_ms >= report.latency_p50_ms);
        let v = serde_json::to_value(&report).unwrap();
        for key in [
            "mean_precision_at_k",
            "mean_recall_at_k",
            "mrr",
            "pass_at_k",
            "pass_pow_k",
            "latency_p50_ms",
            "latency_p95_ms",
        ] {
            assert!(v.get(key).is_some(), "missing key {key}");
        }
        store.record_eval_run(&to_record(&report, true)).unwrap();
        let history = store.eval_history(10).unwrap();
        assert_eq!(history.len(), 1);
        assert!(history[0].gate_passed);
    }

    #[test]
    fn eval_gate_fails_on_regression_and_passes_on_equal() {
        let root = tmp_root("gate");
        let store = Store::open(&root).unwrap();
        seed(&store);
        let cases = vec![GoldenCase {
            query: "cors preflight express".into(),
            persona: Some("coder".into()),
            expect_any: vec!["cors".into()],
            k: 3,
        }];
        let report = evaluate(&store, &cases).unwrap();
        let baseline = serde_json::to_value(&report).unwrap();
        let ok = check_gate(&report, &baseline, DEFAULT_GATE_TOLERANCE);
        assert!(ok.passed, "{}", ok.detail);

        let mut worse = baseline.clone();
        worse["pass_pow_k"] = json!(report.pass_pow_k + 0.5);
        let failed = check_gate(&report, &worse, DEFAULT_GATE_TOLERANCE);
        assert!(!failed.passed);
        assert!(failed.detail.contains("pass_pow_k"));

        let empty = json!({});
        assert!(!check_gate(&report, &empty, DEFAULT_GATE_TOLERANCE).passed);
    }

    #[test]
    fn synthetic_library_is_deterministic_and_evaluable() {
        let (drafts, cases) = synthetic_library(50);
        assert_eq!(drafts.len(), 50);
        assert_eq!(cases.len(), SYNTHETIC_CASES);
        let root = tmp_root("synthetic");
        let store = Store::open(&root).unwrap();
        for d in drafts {
            store.add_route(d).unwrap();
        }
        let report = evaluate(&store, &cases).unwrap();
        assert_eq!(report.cases, cases.len());
        assert!(report.mrr > 0.8, "synthetic mrr {}", report.mrr);
        assert!(report.latency_p95_ms >= report.latency_p50_ms);
    }
}
