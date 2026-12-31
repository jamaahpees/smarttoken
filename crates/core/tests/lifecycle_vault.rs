use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Duration, TimeZone, Utc};
use smarttoken_core::store::compute_confidence;
use smarttoken_core::{
    KnowledgePath, RouteDraft, RouteStats, Store, StoreError, VaultFilter, VAULT_MAX_FILE_BYTES,
};

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("smarttoken-lv-{tag}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn draft(sig: &str) -> RouteDraft {
    RouteDraft {
        problem_sig: sig.into(),
        task_type: "bugfix".into(),
        stack: vec!["node".into()],
        tool_version: String::new(),
        persona: vec!["coder".into()],
        scope: "project".into(),
        source: "test".into(),
        verify_cmd: "cargo test".into(),
        body: format!("body for {sig}"),
    }
}

#[test]
fn confidence_is_deterministic_bounded_and_decays() {
    let mut route = smarttoken_core::Route {
        id: "rt-x".into(),
        problem_sig: "CORS preflight".into(),
        task_type: "bugfix".into(),
        stack: vec![],
        tool_version: String::new(),
        persona: vec!["coder".into()],
        scope: "project".into(),
        source: "test".into(),
        status: "verified".into(),
        verify_cmd: String::new(),
        merged_from: vec![],
        merged_into: None,
        pinned: false,
        confidence: 0.5,
        created_at: "2026-01-01T00:00:00+00:00".into(),
        updated_at: "2026-01-01T00:00:00+00:00".into(),
        body: String::new(),
        score: 0.0,
    };
    let stats = RouteStats {
        ok: 2,
        fail: 1,
        last_success_at: Some("2026-01-01T00:00:00+00:00".into()),
    };
    let t0 = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    let c0 = compute_confidence(Some(&stats), &route, t0);
    let c0_again = compute_confidence(Some(&stats), &route, t0);
    assert_eq!(c0, c0_again, "same inputs and clock must be deterministic");
    assert!((0.3..=0.9).contains(&c0));
    assert!(c0 > 0.5);

    let later = compute_confidence(Some(&stats), &route, t0 + Duration::days(180));
    assert!(later < c0, "older evidence must decay: {later} vs {c0}");
    assert!(later >= 0.3);

    route.updated_at = "not-a-date".into();
    let invalid = compute_confidence(None, &route, t0);
    assert!((0.3..=0.9).contains(&invalid));
}

#[test]
fn promote_requires_evidence_and_never_promotes_without_it() {
    let root = tmp_dir("promote");
    let store = Store::open(&root).unwrap();
    let now = Utc::now() + Duration::minutes(1);
    let r = store.add_route(draft("CORS preflight fails")).unwrap();
    // A no-evidence promote fails and leaves status untouched.
    let err = store.promote_route(&r.id, now).unwrap_err();
    assert!(matches!(err, StoreError::Validation(_)));
    assert_eq!(store.get_route(&r.id).unwrap().unwrap().status, "draft");

    // Testing status alone is not enough.
    let mut testing = store.get_route(&r.id).unwrap().unwrap();
    testing.status = "testing".into();
    store.save_route(&testing).unwrap();
    store
        .record_event(&r.id, "testing", None, "manual testing note")
        .unwrap();
    assert!(store.promote_route(&r.id, now).is_err());
    assert_eq!(store.get_route(&r.id).unwrap().unwrap().status, "testing");

    // A verify event with non-empty evidence allows promotion.
    store
        .record_event(&r.id, "verify", Some("coder"), "cargo test exit 0")
        .unwrap();
    let promoted = store.promote_route(&r.id, now).unwrap();
    assert_eq!(promoted.status, "verified");
    assert!(promoted.confidence > 0.5);
}

#[test]
fn evolve_decays_old_verified_routes_to_stale() {
    let root = tmp_dir("evolve");
    let store = Store::open(&root).unwrap();
    let r = store.add_route(draft("old verified route")).unwrap();
    store
        .record_event(&r.id, "verify", None, "exit 0 evidence")
        .unwrap();
    let fresh = store.promote_route(&r.id, Utc::now()).unwrap();
    assert_eq!(fresh.status, "verified");

    // 400 days later, freshness decay pushes confidence below 0.45.
    let future = Utc::now() + Duration::days(400);
    let report = store.evolve_routes(future).unwrap();
    assert!(report.checked >= 1);
    let transition = report
        .transitions
        .iter()
        .find(|t| t.id == r.id)
        .expect("verified route should transition");
    assert_eq!(transition.from, "verified");
    assert_eq!(transition.to, "stale");
    assert!(transition.confidence < 0.45);
    let route = store.get_route(&r.id).unwrap().unwrap();
    assert_eq!(route.status, "stale");
    assert_eq!(route.confidence, transition.confidence);

    // Re-running at the same clock is idempotent.
    let again = store.evolve_routes(future).unwrap();
    assert!(again.transitions.iter().all(|t| t.id != r.id));
}

#[test]
fn evolve_promotes_testing_only_with_verify_evidence() {
    let root = tmp_dir("evolve-promote");
    let store = Store::open(&root).unwrap();
    // Evaluate at a clock just before the events so freshness clamps to 1.0.
    let now = Utc::now() - Duration::seconds(5);
    let r = store.add_route(draft("testing with evidence")).unwrap();
    store.record_event(&r.id, "verify", None, "exit 0").unwrap();
    store
        .record_event(&r.id, "verify", None, "exit 0 again")
        .unwrap();
    let mut testing = store.get_route(&r.id).unwrap().unwrap();
    testing.status = "testing".into();
    testing.updated_at = now.to_rfc3339();
    store.save_route(&testing).unwrap();
    let report = store.evolve_routes(now).unwrap();
    assert!(report
        .transitions
        .iter()
        .any(|t| t.id == r.id && t.from == "testing" && t.to == "verified"));
    assert_eq!(store.get_route(&r.id).unwrap().unwrap().status, "verified");
}

#[test]
fn prune_proposes_then_applies_reversible_cleanup() {
    let root = tmp_dir("prune");
    let store = Store::open(&root).unwrap();
    let low = store.add_route(draft("frequently failing draft")).unwrap();
    for _ in 0..3 {
        store.record_event(&low.id, "fail", None, "exit 1").unwrap();
    }
    let good = store.add_route(draft("verified healthy route")).unwrap();
    store
        .record_event(&good.id, "verify", None, "exit 0")
        .unwrap();
    let now = Utc::now() + Duration::minutes(1);
    let report = store.prune_routes(now, 0.45, false).unwrap();
    assert!(!report.applied);
    let cand = report
        .candidates
        .iter()
        .find(|c| c.id == low.id)
        .expect("low-confidence draft candidate");
    assert_eq!(cand.from, "draft");
    assert_eq!(cand.to, "archived");
    assert!(cand.confidence < 0.45);
    assert!(report.candidates.iter().all(|c| c.id != good.id));
    assert_eq!(report.kept, 1);
    // Proposal is read-only: route is still draft with its markdown file.
    assert_eq!(store.get_route(&low.id).unwrap().unwrap().status, "draft");
    assert!(store.routes_dir().join(format!("{}.md", low.id)).is_file());

    let applied = store.prune_routes(now, 0.45, true).unwrap();
    assert!(applied.applied);
    assert_eq!(
        store.get_route(&low.id).unwrap().unwrap().status,
        "archived"
    );
    assert!(store.routes_dir().join(format!("{}.md", low.id)).is_file());
    let events = store.events_for(&low.id).unwrap();
    assert!(events.iter().any(|e| e.kind == "archive"));
}

fn seed_library(store: &Store) {
    let r1 = store.add_route(draft("CORS preflight fails")).unwrap();
    store
        .record_event(&r1.id, "verify", None, "curl exit 0 HTTP 204")
        .unwrap();
    let r2 = store.add_route(draft("SQLite database locked")).unwrap();
    store
        .save_path(&KnowledgePath {
            id: "kp-test001".into(),
            title: "HTTP stack path".into(),
            task_type: "bugfix".into(),
            stack: vec!["node".into()],
            route_ids: vec![r2.id.clone()],
            version: 1,
            created_at: Utc::now().to_rfc3339(),
            body: "Combined SQLite notes".into(),
        })
        .unwrap();
}

#[test]
fn vault_round_trip_merges_without_deleting_or_duplicating() {
    let src_root = tmp_dir("vault-src");
    let store = Store::open(&src_root).unwrap();
    seed_library(&store);
    let vault_dir = tmp_dir("vault-out").join("bundle");
    let manifest = store
        .export_vault(&vault_dir, &VaultFilter::default())
        .unwrap();
    assert_eq!(manifest.format, "smarttoken-vault");
    assert_eq!(manifest.version, 1);
    assert_eq!(manifest.routes, 2);
    assert_eq!(manifest.paths, 1);
    assert_eq!(manifest.files.len(), 3);
    for f in &manifest.files {
        assert!(f.sha256.len() == 64);
        assert!(vault_dir.join(&f.path).is_file());
    }
    assert!(vault_dir.join("manifest.json").is_file());
    // Refuse overwriting an existing bundle destination.
    assert!(store
        .export_vault(&vault_dir, &VaultFilter::default())
        .is_err());

    let dst_root = tmp_dir("vault-dst");
    let dst = Store::open(&dst_root).unwrap();
    let report = dst.import_vault(&vault_dir, false).unwrap();
    assert_eq!(report.files_verified, 3);
    assert_eq!(report.imported_routes, 2);
    assert_eq!(report.imported_paths, 1);
    assert_eq!(report.skipped_routes, 0);
    let routes = dst.list_routes().unwrap();
    assert_eq!(routes.len(), 2);
    assert!(routes.iter().any(|r| r.status == "verified"));
    assert_eq!(dst.list_paths().unwrap().len(), 1);

    // Re-import without overwrite skips existing rows and keeps counts.
    let again = dst.import_vault(&vault_dir, false).unwrap();
    assert_eq!(again.imported_routes, 0);
    assert_eq!(again.skipped_routes, 2);
    assert_eq!(again.skipped_paths, 1);
    assert_eq!(dst.list_routes().unwrap().len(), 2);
}

#[test]
fn vault_import_rejects_tamper_secret_and_bad_manifest_before_writing() {
    let src_root = tmp_dir("vault-sec-src");
    let store = Store::open(&src_root).unwrap();
    seed_library(&store);
    let base = tmp_dir("vault-sec-out");

    // Tampered content (same length, different hash).
    let tampered = base.join("tampered");
    let manifest = store
        .export_vault(&tampered, &VaultFilter::default())
        .unwrap();
    let route_rel = manifest
        .files
        .iter()
        .find(|f| f.path.starts_with("routes/"))
        .unwrap()
        .path
        .clone();
    let route_file = tampered.join(&route_rel);
    let mut bytes = std::fs::read(&route_file).unwrap();
    let first = bytes.iter().position(|b| *b == b'C').unwrap_or(0);
    bytes[first] = if bytes[first] == b'C' { b'X' } else { b'C' };
    std::fs::write(&route_file, &bytes).unwrap();
    let dst_root = tmp_dir("vault-sec-dst");
    let dst = Store::open(&dst_root).unwrap();
    let err = dst.import_vault(&tampered, false).unwrap_err();
    assert!(matches!(err, StoreError::Validation(_)));
    assert!(err.to_string().contains("hash mismatch"));
    assert!(dst.list_routes().unwrap().is_empty());

    // Secret-bearing valid-hash bundle is rejected before writes.
    let secret = base.join("secret");
    let mut manifest = store
        .export_vault(&secret, &VaultFilter::default())
        .unwrap();
    let route_rel = manifest
        .files
        .iter()
        .find(|f| f.path.starts_with("routes/"))
        .unwrap()
        .path
        .clone();
    let route_file = secret.join(&route_rel);
    let content = format!(
        "{}\nleaked key sk-abcdef1234567890\n",
        std::fs::read_to_string(&route_file).unwrap()
    );
    std::fs::write(&route_file, content.as_bytes()).unwrap();
    let entry = manifest
        .files
        .iter_mut()
        .find(|f| f.path == route_rel)
        .unwrap();
    entry.size = content.len() as u64;
    entry.sha256 = smarttoken_core::hash::sha256_hex(content.as_bytes());
    std::fs::write(
        secret.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let err = dst.import_vault(&secret, false).unwrap_err();
    assert!(matches!(err, StoreError::Validation(_)));
    assert!(err.to_string().contains("secret"));
    assert!(dst.list_routes().unwrap().is_empty());

    // Path traversal and absurd declared size are rejected via manifest.
    for (name, mutate) in [
        (
            "traversal",
            Box::new(|m: &mut serde_json::Value| {
                m["files"][0]["path"] = serde_json::json!("../escape.md");
            }) as Box<dyn Fn(&mut serde_json::Value)>,
        ),
        (
            "oversize",
            Box::new(|m: &mut serde_json::Value| {
                m["files"][0]["size"] = serde_json::json!(VAULT_MAX_FILE_BYTES as u64 + 1);
            }),
        ),
        (
            "version",
            Box::new(|m: &mut serde_json::Value| {
                m["version"] = serde_json::json!(99);
            }),
        ),
    ] {
        let dir = base.join(name);
        store.export_vault(&dir, &VaultFilter::default()).unwrap();
        let mut m: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap())
                .unwrap();
        mutate(&mut m);
        std::fs::write(
            dir.join("manifest.json"),
            serde_json::to_string_pretty(&m).unwrap(),
        )
        .unwrap();
        let err = dst.import_vault(&dir, false).unwrap_err();
        assert!(matches!(err, StoreError::Validation(_)), "{name}: {err}");
        assert!(dst.list_routes().unwrap().is_empty());
    }
}
