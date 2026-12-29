use std::time::{SystemTime, UNIX_EPOCH};

use smarttoken_core::{RecallQuery, RouteDraft, Store, StoreError};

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
