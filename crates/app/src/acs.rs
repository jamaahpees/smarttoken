use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const ADAPTER_VERSION: &str = "1";
const ACS_MARKER_START: &str = "<!-- smarttoken:start -->";
const ACS_MARKER_END: &str = "<!-- smarttoken:end -->";

const ACS_RULE_BLOCK: &str = "\n<!-- smarttoken:start -->\n## SmartToken route memory (ACS coexistence)\n\n- ACS owns orchestration, task Kanban, decisions, Session Bus, and 9Router. SmartToken owns verified coding routes, evidence, outcome scores, and Knowledge Paths.\n- Before coding, call MCP tool `recall_route` with the task and active persona.\n- After verification succeeds, call `report_outcome` with `kind: \"verify\"` and real evidence (command, exit code, output, commit).\n- Never promote a route to verified without evidence. Never write to ACS DB or 9Router config from SmartToken.\n- Details: `.smarttoken/rules/` and `docs/integrations/acs.md`.\n<!-- smarttoken:end -->\n";

#[derive(Debug, Clone, Serialize)]
pub struct AcsInfo {
    pub installed: bool,
    pub binary: String,
    pub version: String,
    pub home: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRecord {
    pub path: String,
    pub kind: String,
    pub action: String,
    pub backup: Option<String>,
    pub sha_after: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Manifest {
    pub acs_version: String,
    pub adapter_version: String,
    pub last_sync: String,
    pub root: String,
    pub targets: Vec<TargetRecord>,
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn hash_str(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn file_hash(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| hash_str(&s))
}

pub fn detect() -> AcsInfo {
    let home = home_dir().join(".acs");
    let mut binary = String::new();
    let mut version = String::new();
    if let Ok(out) = Command::new("acs").arg("--version").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let Some(v) = text.split_whitespace().last() {
                version = v.to_string();
            }
            binary = "acs".into();
        }
    }
    if version.is_empty() {
        if let Ok(text) = fs::read_to_string(home.join("update.json")) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                version = v["current_version"].as_str().unwrap_or("").to_string();
            }
        }
    }
    let installed = !version.is_empty() || home.join("bin").is_dir();
    if binary.is_empty() {
        let cand = home
            .join("bin")
            .join(if cfg!(windows) { "acs.exe" } else { "acs" });
        if cand.is_file() {
            binary = cand.to_string_lossy().to_string();
        }
    }
    AcsInfo {
        installed,
        binary,
        version,
        home: home.to_string_lossy().to_string(),
    }
}

fn port_free(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn manifest_path(root: &Path) -> PathBuf {
    root.join(".smarttoken")
        .join("integrations")
        .join("acs.json")
}

fn read_manifest(root: &Path) -> Option<Manifest> {
    fs::read_to_string(manifest_path(root))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn write_manifest(root: &Path, m: &Manifest) -> Result<(), String> {
    let p = manifest_path(root);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        &p,
        serde_json::to_string_pretty(m).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn backup_file(path: &Path, backup_dir: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    fs::create_dir_all(backup_dir).ok()?;
    let safe = path.to_string_lossy().replace([':', '\\', '/', ' '], "_");
    let dest = backup_dir.join(format!("{safe}.bak"));
    fs::copy(path, &dest).ok()?;
    Some(dest.to_string_lossy().to_string())
}

fn smarttoken_entry(root: &Path) -> Value {
    json!({
        "command": "smarttoken",
        "args": ["mcp"],
        "env": { "SMARTTOKEN_ROOT": root.to_string_lossy() }
    })
}

fn merge_mcp_json(path: &Path, root: &Path) -> Result<String, String> {
    let mut doc: Value = if path.is_file() {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("{}: invalid JSON: {e}", path.display()))?
    } else {
        json!({})
    };
    if !doc.is_object() {
        return Err(format!("{}: root is not an object", path.display()));
    }
    let obj = doc.as_object_mut().unwrap();
    let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
    if !servers.is_object() {
        return Err(format!("{}: mcpServers is not an object", path.display()));
    }
    let entry = smarttoken_entry(root);
    let map = servers.as_object_mut().unwrap();
    if map.get("smarttoken") == Some(&entry) {
        return Ok("unchanged".into());
    }
    map.insert("smarttoken".into(), entry);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(
        path,
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok("merged".into())
}

fn remove_mcp_json(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut doc: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };
    let changed = doc
        .get_mut("mcpServers")
        .and_then(|s| s.as_object_mut())
        .map(|m| m.remove("smarttoken").is_some())
        .unwrap_or(false);
    if changed {
        fs::write(
            path,
            serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn strip_marker_block(text: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        if line.trim() == ACS_MARKER_START {
            skipping = true;
            continue;
        }
        if line.trim() == ACS_MARKER_END {
            skipping = false;
            continue;
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.trim_end().to_string() + "\n"
}

fn ensure_markdown_block(path: &Path) -> Result<String, String> {
    let existing = if path.is_file() {
        fs::read_to_string(path).map_err(|e| e.to_string())?
    } else {
        String::new()
    };
    if existing.contains(ACS_MARKER_START) && existing.contains("ACS coexistence") {
        return Ok("unchanged".into());
    }
    if existing.contains(ACS_MARKER_START) {
        // Replace the old SmartToken block with the ACS-aware one.
        let cleaned = strip_marker_block(&existing);
        let next = format!("{}{}", cleaned.trim_end(), ACS_RULE_BLOCK);
        fs::write(path, next).map_err(|e| e.to_string())?;
        return Ok("updated".into());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut next = existing;
    if next.trim().is_empty() {
        next.push_str("# Agent rules\n");
    }
    if !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(ACS_RULE_BLOCK);
    fs::write(path, next).map_err(|e| e.to_string())?;
    Ok("merged".into())
}

fn merge_hermes_yaml(path: &Path, root: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Ok("skipped".into());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    if text
        .lines()
        .any(|l| l.trim_start().starts_with("smarttoken:"))
    {
        return Ok("unchanged".into());
    }
    let root_s = root.to_string_lossy().replace('\\', "/");
    let block = format!(
        "    smarttoken:\n        command: smarttoken\n        args:\n            - mcp\n        env:\n            SMARTTOKEN_ROOT: \"{root_s}\"\n"
    );
    let mut lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if let Some(idx) = lines.iter().position(|l| l.trim() == "mcp_servers:") {
        lines.insert(idx + 1, block.trim_end().to_string());
        fs::write(path, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
        Ok("merged".into())
    } else {
        let next = format!("{}\nmcp_servers:\n{}", text.trim_end(), block);
        fs::write(path, next).map_err(|e| e.to_string())?;
        Ok("merged".into())
    }
}

fn remove_hermes_yaml(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lines: Vec<&str> = text.lines().collect();
    if let Some(idx) = lines.iter().position(|l| l.trim() == "smarttoken:") {
        let mut end = idx + 1;
        while end < lines.len() {
            let l = lines[end];
            let indent = l.len() - l.trim_start().len();
            if l.trim().is_empty() || indent <= 4 {
                break;
            }
            end += 1;
        }
        let mut next: Vec<&str> = vec![];
        next.extend_from_slice(&lines[..idx]);
        next.extend_from_slice(&lines[end..]);
        fs::write(path, next.join("\n") + "\n").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn targets(root: &Path) -> Vec<(PathBuf, &'static str)> {
    let home = home_dir();
    let mut list: Vec<(PathBuf, &'static str)> = vec![
        (root.join(".mcp.json"), "mcp_json"),
        (root.join("AGENTS.md"), "markdown"),
        (root.join("CLAUDE.md"), "markdown"),
    ];
    let ag = home
        .join(".gemini")
        .join("antigravity")
        .join("mcp_config.json");
    if ag.is_file() {
        list.push((ag, "mcp_json"));
    }
    let ag_cli = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("mcp_config.json");
    if ag_cli.is_file() {
        list.push((ag_cli, "mcp_json"));
    }
    let hermes = home.join(".hermes").join("config.yaml");
    if hermes.is_file() {
        list.push((hermes, "hermes_yaml"));
    }
    list
}

fn apply_all(root: &Path, info: &AcsInfo) -> Result<Manifest, String> {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let backup_dir = root
        .join(".smarttoken")
        .join("backups")
        .join(format!("acs-{stamp}"));
    let mut records = vec![];
    for (path, kind) in targets(root) {
        // CLAUDE.md is only touched when it already exists; AGENTS.md is always created.
        if kind == "markdown"
            && path.file_name().and_then(|s| s.to_str()) == Some("CLAUDE.md")
            && !path.is_file()
        {
            continue;
        }
        let backup = backup_file(&path, &backup_dir);
        let action = match kind {
            "mcp_json" => merge_mcp_json(&path, root)?,
            "markdown" => ensure_markdown_block(&path)?,
            "hermes_yaml" => merge_hermes_yaml(&path, root)?,
            _ => "skipped".into(),
        };
        records.push(TargetRecord {
            path: path.to_string_lossy().to_string(),
            kind: kind.to_string(),
            action,
            backup,
            sha_after: file_hash(&path),
        });
    }
    let manifest = Manifest {
        acs_version: info.version.clone(),
        adapter_version: ADAPTER_VERSION.into(),
        last_sync: Utc::now().to_rfc3339(),
        root: root.to_string_lossy().to_string(),
        targets: records,
    };
    write_manifest(root, &manifest)?;
    Ok(manifest)
}

fn check_target(rec: &TargetRecord) -> bool {
    let path = Path::new(&rec.path);
    match rec.kind.as_str() {
        "mcp_json" => fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .map(|v| v["mcpServers"]["smarttoken"]["command"].as_str() == Some("smarttoken"))
            .unwrap_or(false),
        "markdown" => fs::read_to_string(path)
            .map(|t| t.contains(ACS_MARKER_START) && t.contains("ACS coexistence"))
            .unwrap_or(false),
        "hermes_yaml" => fs::read_to_string(path)
            .map(|t| t.lines().any(|l| l.trim() == "smarttoken:"))
            .unwrap_or(false),
        _ => false,
    }
}

pub fn preflight(root: &Path) -> Result<Value, String> {
    let info = detect();
    let ports: Vec<Value> = [4317u16, 4318, 20128, 20130]
        .iter()
        .map(|p| json!({ "port": p, "free": port_free(*p) }))
        .collect();
    let targets: Vec<Value> = targets(root)
        .into_iter()
        .map(|(p, k)| json!({ "path": p.to_string_lossy(), "kind": k, "exists": p.is_file() }))
        .collect();
    Ok(json!({
        "acs": info,
        "ports": ports,
        "targets": targets,
        "writes": "none (preflight is read-only)",
    }))
}

pub fn install(root: &Path) -> Result<Value, String> {
    let info = detect();
    if !info.installed {
        return Err("ACS not detected (acs binary / ~/.acs not found)".into());
    }
    let manifest = apply_all(root, &info)?;
    Ok(
        json!({ "installed": true, "acs_version": manifest.acs_version, "adapter_version": manifest.adapter_version, "targets": manifest.targets, "manifest": manifest_path(root).to_string_lossy() }),
    )
}

pub fn sync(root: &Path) -> Result<Value, String> {
    let info = detect();
    let prev = read_manifest(root);
    let manifest = apply_all(root, &info)?;
    Ok(json!({
        "synced": true,
        "acs_version": manifest.acs_version,
        "previous_acs_version": prev.map(|p| p.acs_version),
        "targets": manifest.targets.iter().map(|t| json!({"path": t.path, "action": t.action})).collect::<Vec<_>>(),
    }))
}

pub fn status(root: &Path) -> Result<Value, String> {
    let info = detect();
    let manifest = read_manifest(root);
    let checks: Vec<Value> = manifest
        .as_ref()
        .map(|m| {
            m.targets
                .iter()
                .map(|t| json!({"path": t.path, "kind": t.kind, "ok": check_target(t)}))
                .collect()
        })
        .unwrap_or_default();
    let all_ok = !checks.is_empty() && checks.iter().all(|c| c["ok"] == true);
    Ok(json!({
        "acs": info,
        "manifest": manifest,
        "checks": checks,
        "all_ok": all_ok,
        "needs_sync": manifest.is_none() || !all_ok,
    }))
}

pub fn verify(root: &Path) -> Result<Value, String> {
    let st = status(root)?;
    if st["all_ok"] == true {
        Ok(st)
    } else {
        Err(format!(
            "ACS integration check failed: {}",
            serde_json::to_string(&st).unwrap_or_default()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("smarttoken-acs-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn mcp_json_merge_is_idempotent_and_preserves_other_servers() {
        let root = tmp("mcp");
        let path = root.join(".mcp.json");
        fs::write(
            &path,
            r#"{"mcpServers":{"acs-core":{"command":"acs","args":["mcp","serve"]}}}"#,
        )
        .unwrap();
        assert_eq!(merge_mcp_json(&path, &root).unwrap(), "merged");
        assert_eq!(merge_mcp_json(&path, &root).unwrap(), "unchanged");
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["acs-core"]["command"], "acs");
        assert_eq!(v["mcpServers"]["smarttoken"]["command"], "smarttoken");
        remove_mcp_json(&path).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v["mcpServers"]["acs-core"].is_object());
        assert!(v["mcpServers"]["smarttoken"].is_null());
    }

    #[test]
    fn markdown_block_is_idempotent_and_removable() {
        let root = tmp("md");
        let path = root.join("AGENTS.md");
        fs::write(&path, "# Rules\n\nACS rules here.\n").unwrap();
        assert_eq!(ensure_markdown_block(&path).unwrap(), "merged");
        assert_eq!(ensure_markdown_block(&path).unwrap(), "unchanged");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("ACS rules here."));
        assert_eq!(text.matches(ACS_MARKER_START).count(), 1);
        let cleaned = strip_marker_block(&text);
        assert!(cleaned.contains("ACS rules here."));
        assert!(!cleaned.contains(ACS_MARKER_START));
    }

    #[test]
    fn hermes_yaml_insert_and_remove() {
        let root = tmp("hermes");
        let path = root.join("config.yaml");
        fs::write(
            &path,
            "mcp_servers:\n    acs-core:\n        command: acs\nplugins:\n    enabled: []\n",
        )
        .unwrap();
        assert_eq!(merge_hermes_yaml(&path, &root).unwrap(), "merged");
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("smarttoken:"));
        assert!(text.contains("acs-core:"));
        remove_hermes_yaml(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("smarttoken:"));
        assert!(text.contains("acs-core:"));
    }
}

#[allow(clippy::items_after_test_module)]
pub fn uninstall(root: &Path) -> Result<Value, String> {
    let manifest = read_manifest(root).ok_or("no ACS integration manifest found")?;
    let mut removed = vec![];
    for rec in &manifest.targets {
        let path = Path::new(&rec.path);
        match rec.kind.as_str() {
            "mcp_json" => remove_mcp_json(path)?,
            "markdown" => {
                if let Ok(text) = fs::read_to_string(path) {
                    if text.contains(ACS_MARKER_START) {
                        let next = strip_marker_block(&text);
                        fs::write(path, next).map_err(|e| e.to_string())?;
                    }
                }
            }
            "hermes_yaml" => remove_hermes_yaml(path)?,
            _ => {}
        }
        removed.push(rec.path.clone());
    }
    let mp = manifest_path(root);
    if mp.is_file() {
        fs::remove_file(&mp).map_err(|e| e.to_string())?;
    }
    Ok(json!({ "uninstalled": true, "cleaned": removed }))
}
