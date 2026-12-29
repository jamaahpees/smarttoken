use serde_json::{json, Value};
use smarttoken_core::{KnowledgePath, Store};

fn strip_fences(s: &str) -> String {
    let t = s.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.trim_start_matches("json").trim_start_matches('\n');
        return rest.trim_end_matches("```").trim().to_string();
    }
    t.to_string()
}

/// Optional high-IQ LLM compaction. User-triggered only. Engine validates every patch.
pub fn compact_with_llm(
    store: &Store,
    model: &str,
    base_url: &str,
    api_key: &str,
    budget_tokens: usize,
    apply: bool,
) -> Result<Value, String> {
    let est = store.compact_estimate().map_err(|e| e.to_string())?;
    if est.clusters.is_empty() {
        return Ok(json!({ "proposals": [], "applied": [], "message": "no clusters" }));
    }
    let mut spent_estimate = 0usize;
    let mut proposals = vec![];
    let mut applied_paths: Vec<KnowledgePath> = vec![];
    let ts = Store::now_string();
    for cluster in &est.clusters {
        let mut routes_json = vec![];
        for rid in &cluster.route_ids {
            if let Some(r) = store.get_route(rid).map_err(|e| e.to_string())? {
                routes_json.push(json!({
                    "id": r.id,
                    "problem_sig": r.problem_sig,
                    "task_type": r.task_type,
                    "stack": r.stack,
                    "tool_version": r.tool_version,
                    "verify_cmd": r.verify_cmd,
                    "body": r.body.chars().take(3000).collect::<String>(),
                    "status": r.status,
                }));
            }
        }
        let prompt = format!(
            "Compact these verified coding routes into ONE knowledge path. Do not invent steps. Keep unique gotchas and every verify_cmd. If they conflict (different verify_cmd or incompatible versions), return conflict=true and do not merge. Output strict JSON only: {{\"canonical_id\":\"...\",\"merged_from\":[\"...\"],\"archive\":[\"...\"],\"title\":\"...\",\"steps\":[\"...\"],\"gotchas\":[\"...\"],\"verify_cmd\":[\"...\"],\"confidence\":0.0,\"conflict\":false,\"reason\":\"...\"}}\n\nROUTES:\n{}",
            serde_json::to_string_pretty(&routes_json).unwrap_or_default()
        );
        let est_tokens = prompt.chars().count() / 4;
        if spent_estimate + est_tokens > budget_tokens && !proposals.is_empty() {
            break;
        }
        spent_estimate += est_tokens;
        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let body = json!({
            "model": model,
            "temperature": 0,
            "messages": [
                {"role": "system", "content": "You are a precise knowledge compactor. Output strict JSON only."},
                {"role": "user", "content": prompt}
            ]
        });
        let mut req = ureq::post(&url);
        if !api_key.is_empty() {
            req = req.set("Authorization", &format!("Bearer {api_key}"));
        }
        let resp: Value = req
            .send_json(body)
            .map_err(|e| format!("provider error: {e}"))?
            .into_json()
            .map_err(|e| format!("provider response parse error: {e}"))?;
        let content = resp["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("");
        let patch: Value = serde_json::from_str(&strip_fences(content))
            .map_err(|e| format!("invalid patch JSON from model: {e}"))?;
        if patch["conflict"].as_bool().unwrap_or(false) {
            proposals.push(
                json!({ "cluster": cluster.key, "skipped": true, "reason": patch["reason"] }),
            );
            continue;
        }
        let canonical = patch["canonical_id"].as_str().unwrap_or("").to_string();
        if !cluster.route_ids.contains(&canonical) {
            return Err(format!(
                "validator rejected patch: canonical_id {canonical} not in cluster"
            ));
        }
        let mut archive_ids: Vec<String> = patch["archive"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        archive_ids.retain(|x| x != &canonical && cluster.route_ids.contains(x));
        if archive_ids.is_empty() {
            archive_ids = cluster
                .route_ids
                .iter()
                .filter(|x| **x != canonical)
                .cloned()
                .collect();
        }
        let title = patch["title"]
            .as_str()
            .unwrap_or("Knowledge path")
            .to_string();
        let steps: Vec<String> = patch["steps"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let gotchas: Vec<String> = patch["gotchas"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let verify_cmds: Vec<String> = patch["verify_cmd"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let mut body = format!("# {title}\n\n");
        if !steps.is_empty() {
            body.push_str("## Langkah\n");
            for (i, s) in steps.iter().enumerate() {
                body.push_str(&format!("{}. {}\n", i + 1, s));
            }
            body.push('\n');
        }
        if !gotchas.is_empty() {
            body.push_str("## Jebakan\n");
            for g in &gotchas {
                body.push_str(&format!("- {g}\n"));
            }
            body.push('\n');
        }
        if !verify_cmds.is_empty() {
            body.push_str("## Verifikasi\n");
            for v in &verify_cmds {
                body.push_str(&format!("- `{v}`\n"));
            }
            body.push('\n');
        }
        body.push_str(&format!("## Sumber\nRute kanonik: `{canonical}`\n"));
        let path = KnowledgePath {
            id: Store::new_path_id(),
            title,
            task_type: cluster.task_type.clone(),
            stack: cluster.stack.clone(),
            route_ids: cluster.route_ids.clone(),
            version: 1,
            created_at: ts.clone(),
            body,
        };
        proposals.push(json!({
            "cluster": cluster.key,
            "patch": patch,
            "validated": true,
            "archive_ids": archive_ids,
            "path": if apply { Some(&path) } else { None },
        }));
        if apply {
            store.save_path(&path).map_err(|e| e.to_string())?;
            for rid in &archive_ids {
                if let Some(mut r) = store.get_route(rid).map_err(|e| e.to_string())? {
                    r.status = "archived".into();
                    r.merged_into = Some(canonical.clone());
                    r.updated_at = ts.clone();
                    store.save_route(&r).map_err(|e| e.to_string())?;
                    store
                        .record_event(
                            rid,
                            "archive",
                            Some("llm-compact"),
                            &format!("compacted into path {} (canonical {})", path.id, canonical),
                        )
                        .map_err(|e| e.to_string())?;
                }
            }
            applied_paths.push(path);
        }
    }
    Ok(json!({
        "model": model,
        "budget_tokens": budget_tokens,
        "estimated_prompt_tokens": spent_estimate,
        "applied": apply,
        "proposals": proposals,
        "paths_created": applied_paths.len(),
    }))
}
