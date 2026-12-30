use std::time::{SystemTime, UNIX_EPOCH};

use smarttoken_core::recall::HYBRID_MIN_ROUTES;
use smarttoken_core::{RecallQuery, RouteDraft, Store};

fn tmp_root(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("smarttoken-test-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn draft(sig: &str, body: &str) -> RouteDraft {
    RouteDraft {
        problem_sig: sig.into(),
        task_type: "bugfix".into(),
        stack: vec!["node".into()],
        tool_version: String::new(),
        persona: vec!["coder".into()],
        scope: "project".into(),
        source: "test".into(),
        verify_cmd: "cargo test".into(),
        body: body.into(),
    }
}

#[test]
fn store_applies_pragmas_and_indexes() {
    let root = tmp_root("pragmas");
    let store = Store::open(&root).unwrap();
    let journal: String = store
        .conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(journal.to_lowercase(), "wal");
    let sync: i64 = store
        .conn
        .query_row("PRAGMA synchronous", [], |r| r.get(0))
        .unwrap();
    assert_eq!(sync, 1, "synchronous=NORMAL");
    let busy: i64 = store
        .conn
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    assert_eq!(busy, 5000);
    for idx in [
        "idx_route_events_route_kind_created",
        "idx_routes_status_updated",
        "idx_routes_updated",
        "idx_recall_log_created",
    ] {
        let found: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name=?1",
                [idx],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing index {idx}");
    }
}

#[test]
fn outcome_stats_matches_per_route_queries() {
    let root = tmp_root("stats");
    let store = Store::open(&root).unwrap();
    let a = store.add_route(draft("first issue", "body")).unwrap();
    let b = store.add_route(draft("second issue", "body")).unwrap();
    store.record_event(&a.id, "verify", None, "exit 0").unwrap();
    store
        .record_event(&a.id, "verify", None, "exit 0 again")
        .unwrap();
    store.record_event(&a.id, "fail", None, "exit 1").unwrap();
    store.record_event(&b.id, "fail", None, "exit 2").unwrap();
    let stats = store.outcome_stats().unwrap();
    for id in [&a.id, &b.id] {
        let s = stats.get(id).expect("stats entry");
        let (ok, fail) = store.outcome_counts(id).unwrap();
        assert_eq!((s.ok, s.fail), (ok, fail));
        assert_eq!(s.last_success_at, store.last_success_at(id).unwrap());
    }
    let sa = stats.get(&a.id).unwrap();
    assert_eq!((sa.ok, sa.fail), (2, 1));
    assert!(sa.last_success_at.is_some());
    let sb = stats.get(&b.id).unwrap();
    assert_eq!((sb.ok, sb.fail), (0, 1));
    assert!(sb.last_success_at.is_none());
}

#[test]
fn rebuild_is_incremental_by_content_hash_and_model() {
    let root = tmp_root("rebuild");
    let store = Store::open(&root).unwrap();
    let a = store
        .add_route(draft("CORS preflight fails", "body one"))
        .unwrap();
    let _b = store.add_route(draft("SQLite locked", "body two")).unwrap();
    assert_eq!(store.rebuild_from_disk().unwrap(), 0);

    // Simulate a database created before the hash/model columns were filled.
    store
        .conn
        .execute("UPDATE route_vec SET content_hash=NULL", [])
        .unwrap();
    assert_eq!(store.rebuild_from_disk().unwrap(), 2);
    assert_eq!(store.rebuild_from_disk().unwrap(), 0);

    // Single-file edit reloads only that route.
    let file = store.routes_dir().join(format!("{}.md", a.id));
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("\nappended note\n");
    std::fs::write(&file, text).unwrap();
    assert_eq!(store.rebuild_from_disk().unwrap(), 1);
    assert!(store
        .get_route(&a.id)
        .unwrap()
        .unwrap()
        .body
        .contains("appended note"));

    // Model change invalidates cached vectors even when content is unchanged.
    store
        .conn
        .execute("UPDATE route_vec SET embed_model='old-model'", [])
        .unwrap();
    assert_eq!(store.rebuild_from_disk().unwrap(), 2);
    assert_eq!(store.rebuild_from_disk().unwrap(), 0);
}

fn build_large_library(store: &Store) -> String {
    let target = store
        .add_route(draft(
            "CORS preflight fails in Express",
            "verify preflight with curl against cors middleware",
        ))
        .unwrap();
    for i in 0..HYBRID_MIN_ROUTES {
        store
            .add_route(draft(
                &format!("unrelated widget variant{i} initialization"),
                &format!("boilerplate troubleshooting note number {i}"),
            ))
            .unwrap();
    }
    target.id
}

#[test]
fn hybrid_prefilter_finds_target_and_logs_candidates() {
    let root = tmp_root("hybrid");
    let store = Store::open(&root).unwrap();
    let target_id = build_large_library(&store);
    let res = store
        .recall(&RecallQuery {
            query: "cors preflight express".into(),
            persona: Some("coder".into()),
            scope: Some("project".into()),
            budget_tokens: Some(4000),
            limit: Some(5),
        })
        .unwrap();
    assert!(
        res.hits.iter().any(|h| h.route.id == target_id),
        "expected target route in hits"
    );
    let (prefilter, top): (Option<i64>, Option<String>) = store
        .conn
        .query_row(
            "SELECT prefilter_candidates, top_route FROM recall_log ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let prefilter = prefilter.expect("hybrid path should log prefilter candidate count");
    assert!(
        prefilter > 0 && prefilter < (HYBRID_MIN_ROUTES + 1) as i64,
        "prefilter should narrow the library, got {prefilter}"
    );
    assert_eq!(top.as_deref(), Some(res.hits[0].route.id.as_str()));
}

#[test]
fn hybrid_handles_special_character_queries_and_filters() {
    let root = tmp_root("hybrid-special");
    let store = Store::open(&root).unwrap();
    let target_id = build_large_library(&store);
    for q in [
        "cors \"preflight\" OR (express) -- *",
        "cors:preflight NEAR/3 express",
        "unterminated \"quote cors preflight",
        "   ",
    ] {
        let res = store
            .recall(&RecallQuery {
                query: q.into(),
                persona: None,
                scope: None,
                budget_tokens: Some(4000),
                limit: Some(5),
            })
            .unwrap();
        if q.contains("cors") {
            assert!(
                res.hits.iter().any(|h| h.route.id == target_id),
                "query {q:?} should still find target"
            );
        }
    }

    // Filters still apply on the hybrid path.
    let other_persona = store
        .recall(&RecallQuery {
            query: "cors preflight express".into(),
            persona: Some("designer".into()),
            scope: Some("project".into()),
            budget_tokens: Some(4000),
            limit: Some(5),
        })
        .unwrap();
    assert!(other_persona.hits.is_empty());
    let wrong_scope = store
        .recall(&RecallQuery {
            query: "cors preflight express".into(),
            persona: Some("coder".into()),
            scope: Some("global".into()),
            budget_tokens: Some(4000),
            limit: Some(5),
        })
        .unwrap();
    assert!(wrong_scope.hits.is_empty());
}
