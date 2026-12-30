use std::time::{SystemTime, UNIX_EPOCH};

use smarttoken_core::{EvalRunRecord, RecallQuery, RouteDraft, Store, StoreError};

fn tmp_root(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("smarttoken-test-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn draft(sig: &str, stack: &[&str]) -> RouteDraft {
    RouteDraft {
        problem_sig: sig.into(),
        task_type: "bugfix".into(),
        stack: stack.iter().map(|s| s.to_string()).collect(),
        tool_version: String::new(),
        persona: vec!["coder".into()],
        scope: "project".into(),
        source: "test".into(),
        verify_cmd: "cargo test".into(),
        body: "## Langkah\n1. fix it\n".into(),
    }
}

#[test]
fn verify_requires_evidence() {
    let root = tmp_root("evidence");
    let store = Store::open(&root).unwrap();
    let r = store
        .add_route(draft("CORS preflight fails", &["node"]))
        .unwrap();
    assert_eq!(r.status, "draft");
    let err = store
        .record_event(&r.id, "verify", None, "   ")
        .unwrap_err();
    assert!(matches!(err, StoreError::Validation(_)));
    let ev = store
        .record_event(&r.id, "verify", Some("coder"), "curl exit 0 HTTP 204")
        .unwrap();
    assert_eq!(ev.kind, "verify");
    assert_eq!(store.get_route(&r.id).unwrap().unwrap().status, "verified");
}

#[test]
fn secret_is_rejected() {
    let root = tmp_root("secret");
    let store = Store::open(&root).unwrap();
    let mut d = draft("leak key", &["node"]);
    d.body = "use sk-abcdef1234567890".into();
    let err = store.add_route(d).unwrap_err();
    assert!(matches!(err, StoreError::Validation(_)));
}

#[test]
fn recall_respects_budget_and_ranks_verified() {
    let root = tmp_root("recall");
    let store = Store::open(&root).unwrap();
    let a = store
        .add_route(draft(
            "CORS preflight fails in Express",
            &["node", "express"],
        ))
        .unwrap();
    store
        .record_event(&a.id, "verify", None, "curl 204")
        .unwrap();
    let _b = store
        .add_route(draft(
            "CORS preflight fails in Express",
            &["node", "express"],
        ))
        .unwrap();
    let res = store
        .recall(&RecallQuery {
            query: "cors preflight express".into(),
            budget_tokens: Some(400),
            ..Default::default()
        })
        .unwrap();
    assert!(!res.hits.is_empty());
    assert!(res.tokens_used <= 400);
    assert_eq!(res.hits[0].route.status, "verified");
}

#[test]
fn compact_merges_verified_cluster_and_archives_reversibly() {
    let root = tmp_root("compact");
    let store = Store::open(&root).unwrap();
    let a = store
        .add_route(draft("Fix CORS in Express", &["node", "express"]))
        .unwrap();
    let b = store
        .add_route(draft("Fix CORS preflight in Express", &["express", "node"]))
        .unwrap();
    store.record_event(&a.id, "verify", None, "ok a").unwrap();
    store.record_event(&b.id, "verify", None, "ok b").unwrap();
    let est = store.compact_estimate().unwrap();
    assert_eq!(est.clusters.len(), 1);
    let applied = store.compact_apply().unwrap();
    assert_eq!(applied.paths_created.len(), 1);
    assert_eq!(applied.archived_ids.len(), 1);
    let archived = store.get_route(&applied.archived_ids[0]).unwrap().unwrap();
    assert_eq!(archived.status, "archived");
    assert!(archived.merged_into.is_some());
    assert!(!store.events_for(&archived.id).unwrap().is_empty());
}

#[test]
fn impact_reports_token_savings_and_latency() {
    let root = tmp_root("impact");
    let store = Store::open(&root).unwrap();
    let empty = store.impact().unwrap();
    assert_eq!(empty.recalls, 0);
    assert_eq!(empty.tokens_saved, 0);
    assert_eq!(empty.avg_latency_ms, 0.0);
    assert!(empty.avg_latency_ms.is_finite());
    assert!(empty.daily.is_empty());
    assert!(empty.recent.is_empty());

    let a = store
        .add_route(draft(
            "CORS preflight fails in Express",
            &["node", "express"],
        ))
        .unwrap();
    store
        .record_event(&a.id, "verify", None, "curl 204")
        .unwrap();
    let _b = store
        .add_route(draft(
            "SQLite database is locked during migration",
            &["rust", "sqlite"],
        ))
        .unwrap();

    let res = store
        .recall(&RecallQuery {
            query: "cors preflight express".into(),
            budget_tokens: Some(4000),
            ..Default::default()
        })
        .unwrap();
    assert!(!res.hits.is_empty());

    let report = store.impact().unwrap();
    assert_eq!(report.recalls, 1);
    assert_eq!(report.hit_recalls, 1);
    assert_eq!(report.active_routes, 2);
    assert_eq!(report.verified_routes, 1);
    assert_eq!(report.tokens_used, res.tokens_used);
    assert!(report.library_tokens > res.tokens_used);
    assert_eq!(report.baseline_tokens, report.library_tokens);
    assert_eq!(
        report.tokens_saved,
        report.baseline_tokens - report.tokens_used
    );
    assert!(report.savings_pct > 0.0 && report.savings_pct < 100.0);
    assert!(report.context_reduction_x > 1.0);
    assert!(report.avg_latency_ms >= 0.0 && report.avg_latency_ms.is_finite());
    assert!(report.p95_latency_ms >= report.p50_latency_ms);
    assert!(report.est_read_ms_saved > 0.0);
    assert_eq!(report.assumed_tokens_per_sec, 1000);
    assert_eq!(report.recent.len(), 1);
    assert_eq!(report.recent[0].query, "cors preflight express");
    assert_eq!(report.recent[0].hits, res.hits.len());
    assert_eq!(report.recent[0].candidates, res.hits.len());
    assert_eq!(report.daily.len(), 1);
    assert_eq!(report.daily[0].tokens_saved, report.tokens_saved);

    // A recall with zero hits still counts as a call, but never as token savings.
    let miss = store
        .recall(&RecallQuery {
            query: "zzzz unrelated employer payroll".into(),
            persona: Some("security".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(miss.hits.is_empty());
    let report2 = store.impact().unwrap();
    assert_eq!(report2.recalls, 2);
    assert_eq!(report2.hit_recalls, 1);
    assert_eq!(report2.tokens_saved, report.tokens_saved);
    assert_eq!(report2.baseline_tokens, report.baseline_tokens);

    // Repeat hit accumulates totals across calls.
    store
        .recall(&RecallQuery {
            query: "cors preflight express".into(),
            ..Default::default()
        })
        .unwrap();
    let report3 = store.impact().unwrap();
    assert_eq!(report3.recalls, 3);
    assert_eq!(report3.hit_recalls, 2);
    assert_eq!(report3.tokens_saved, report.tokens_saved * 2);
    assert_eq!(report3.recent.len(), 3);
    assert_eq!(report3.daily.len(), 1);
}

#[test]
fn recall_log_redacts_secret_queries() {
    let root = tmp_root("impact-secret");
    let store = Store::open(&root).unwrap();
    let _ = store
        .recall(&RecallQuery {
            query: "use key sk-abcdef1234567890 to call api".into(),
            ..Default::default()
        })
        .unwrap();
    let report = store.impact().unwrap();
    assert_eq!(report.recalls, 1);
    assert_eq!(report.recent[0].query, "[redacted]");
}

#[test]
fn impact_exposes_trend_eval_history_and_prunes_telemetry() {
    let root = tmp_root("impact-ext");
    let store = Store::open(&root).unwrap();
    let r = store
        .add_route(draft("CORS preflight fails", &["node"]))
        .unwrap();
    store
        .recall(&RecallQuery {
            query: "cors preflight".into(),
            ..Default::default()
        })
        .unwrap();
    let report = store.impact().unwrap();
    assert_eq!(report.daily.len(), 1);
    assert!(report.daily[0].p95_latency_ms >= 0.0);
    assert!(report.daily[0].p95_latency_ms.is_finite());
    assert_eq!(report.recent.len(), 1);
    assert_eq!(report.recent[0].top_route.as_deref(), Some(r.id.as_str()));
    assert!(report.recent[0].prefilter_candidates.is_none());
    assert!(!report.recent[0].cache_hit);

    let record = |passed: bool| EvalRunRecord {
        cases: 10,
        passed: if passed { 10 } else { 5 },
        pass_rate: if passed { 1.0 } else { 0.5 },
        mean_precision_at_k: 0.8,
        mean_recall_at_k: 0.9,
        mrr: 0.85,
        pass_at_k: 1.0,
        pass_pow_k: 1.0,
        latency_p50_ms: 0.2,
        latency_p95_ms: 0.4,
        gate_passed: passed,
    };
    store.record_eval_run(&record(true)).unwrap();
    store.record_eval_run(&record(false)).unwrap();
    let report = store.impact().unwrap();
    assert_eq!(report.eval_history.len(), 2);
    assert_eq!(report.eval_history[0].passed, 5, "newest first");
    assert!(!report.eval_history[0].gate_passed);
    assert_eq!(store.prune_eval_runs(1).unwrap(), 1);
    assert_eq!(store.eval_history(10).unwrap().len(), 1);

    // Retention prune removes old recall logs only.
    store
        .conn
        .execute(
            "INSERT INTO recall_log(query, tokens_used, budget_tokens, hits, candidates,
                baseline_tokens, latency_us, created_at)
             VALUES('old', 1, 1, 0, 0, 0, 100, '2000-01-01T00:00:00+00:00')",
            [],
        )
        .unwrap();
    assert_eq!(store.prune_recall_log(30).unwrap(), 1);
    assert_eq!(store.impact().unwrap().recalls, 1);
}

#[test]
fn runtime_pause_flag_persists_in_meta() {
    let root = tmp_root("pause");
    let store = Store::open(&root).unwrap();
    assert!(!store.is_paused().unwrap());
    store.set_paused(true).unwrap();
    assert!(store.is_paused().unwrap());
    // Persists across a fresh open of the same store.
    drop(store);
    let reopened = Store::open(&root).unwrap();
    assert!(reopened.is_paused().unwrap());
    reopened.set_paused(false).unwrap();
    assert!(!reopened.is_paused().unwrap());
}

#[test]
fn markdown_roundtrip_rebuilds_db() {
    let root = tmp_root("rebuild");
    {
        let store = Store::open(&root).unwrap();
        let r = store
            .add_route(draft("Roundtrip route", &["rust"]))
            .unwrap();
        store
            .record_event(&r.id, "verify", None, "cargo test ok")
            .unwrap();
    }
    std::fs::remove_file(root.join(".smarttoken/data/smarttoken.db")).unwrap();
    let store = Store::open(&root).unwrap();
    let routes = store.list_routes().unwrap();
    assert_eq!(routes.len(), 1);
    assert_eq!(routes[0].problem_sig, "Roundtrip route");
}
