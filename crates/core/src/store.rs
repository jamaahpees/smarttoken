use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::embedding::{EMBED_DIMS, EMBED_MODEL_ID};
use crate::hash::sha256_hex;
use crate::model::{
    EvalRun, EvalRunRecord, Event, EvolveReport, KnowledgePath, LifecycleChange, PruneReport,
    Route, RouteDraft, RouteStats, VaultFileEntry, VaultFilter, VaultImportReport, VaultManifest,
};

pub const VAULT_FORMAT: &str = "smarttoken-vault";
pub const VAULT_VERSION: u32 = 1;
pub const VAULT_MAX_FILES: usize = 5000;
pub const VAULT_MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
pub const VAULT_MAX_TOTAL_BYTES: usize = 20 * 1024 * 1024;
pub const CONFIDENCE_MIN: f64 = 0.3;
pub const CONFIDENCE_MAX: f64 = 0.9;
pub const EVOLVE_STALE_BELOW: f64 = 0.45;
pub const EVOLVE_VERIFY_AT_LEAST: f64 = 0.75;

/// Deterministic decayed confidence in [0.3, 0.9] from verified/failed events
/// and age of the latest success (or route update). `now` is injectable so
/// decay is testable without system-clock dependence.
pub fn compute_confidence(stats: Option<&RouteStats>, route: &Route, now: DateTime<Utc>) -> f64 {
    let ok = stats.map(|s| s.ok).unwrap_or(0) as f64;
    let fail = stats.map(|s| s.fail).unwrap_or(0) as f64;
    let success = (ok + 1.0) / (ok + fail + 2.0);
    let ts = stats
        .and_then(|s| s.last_success_at.as_deref())
        .filter(|s| !s.is_empty())
        .unwrap_or(if route.updated_at.is_empty() {
            &route.created_at
        } else {
            &route.updated_at
        });
    let fresh = match DateTime::parse_from_rfc3339(ts) {
        Ok(dt) => {
            let days = (now - dt.with_timezone(&Utc)).num_seconds().max(0) as f64 / 86400.0;
            (-days / 90.0).exp()
        }
        Err(_) => 0.5,
    };
    (CONFIDENCE_MIN + (CONFIDENCE_MAX - CONFIDENCE_MIN) * success * fresh)
        .clamp(CONFIDENCE_MIN, CONFIDENCE_MAX)
}

#[derive(Debug)]
pub enum StoreError {
    Io(String),
    Db(String),
    Validation(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "io error: {e}"),
            StoreError::Db(e) => write!(f, "db error: {e}"),
            StoreError::Validation(e) => write!(f, "validation error: {e}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::Io(e.to_string())
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Db(e.to_string())
    }
}

pub struct Store {
    pub root: PathBuf,
    pub conn: Connection,
}

const SECRET_PATTERNS: &[&str] = &[
    "sk-",
    "ghp_",
    "github_pat_",
    "AKIA",
    "-----BEGIN PRIVATE KEY",
    "-----BEGIN RSA PRIVATE KEY",
    "xoxb-",
    "AIza",
];

pub fn scan_secrets(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    for pat in SECRET_PATTERNS {
        if text.contains(pat) || lower.contains(&pat.to_lowercase()) {
            return Some((*pat).to_string());
        }
    }
    for line in text.lines() {
        let l = line.to_lowercase();
        if (l.contains("password=")
            || l.contains("password:")
            || l.contains("api_key=")
            || l.contains("secret="))
            && line.len() > 24
        {
            return Some("credential assignment".to_string());
        }
    }
    None
}

fn now() -> String {
    Utc::now().to_rfc3339()
}

fn new_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{:x}", nanos)
}

fn sanitize_single_line(v: &str) -> String {
    v.replace(['\r', '\n'], " ").trim().to_string()
}

fn quote(v: &str) -> String {
    format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
}

fn parse_list(v: &str) -> Vec<String> {
    let t = v.trim();
    if t.is_empty() || t == "[]" {
        return vec![];
    }
    let inner = t.trim_start_matches('[').trim_end_matches(']');
    inner
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn unquote(v: &str) -> String {
    let t = v.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        t.to_string()
    }
}

fn parse_bool(v: &str) -> bool {
    matches!(v.trim(), "true" | "1" | "yes")
}

fn route_to_markdown(r: &Route) -> String {
    let stack = r.stack.join(", ");
    let persona = r.persona.join(", ");
    let merged_from = r.merged_from.join(", ");
    format!(
        "---\nid: {}\nproblem_sig: {}\ntask_type: {}\nstack: [{}]\ntool_version: {}\npersona: [{}]\nscope: {}\nsource: {}\nstatus: {}\nverify_cmd: {}\nmerged_from: [{}]\nmerged_into: {}\npinned: {}\nconfidence: {:.4}\ncreated_at: {}\nupdated_at: {}\n---\n\n{}\n",
        r.id,
        quote(&sanitize_single_line(&r.problem_sig)),
        sanitize_single_line(&r.task_type),
        stack,
        quote(&sanitize_single_line(&r.tool_version)),
        persona,
        r.scope,
        r.source,
        r.status,
        quote(&sanitize_single_line(&r.verify_cmd)),
        merged_from,
        r.merged_into.clone().unwrap_or_default(),
        r.pinned,
        r.confidence.clamp(0.0, 1.0),
        r.created_at,
        r.updated_at,
        r.body
    )
}

fn parse_route_markdown(text: &str) -> Option<Route> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut fields = std::collections::HashMap::new();
    let mut body_start = 0usize;
    let mut idx = 1usize;
    for line in text.lines().skip(1) {
        idx += 1;
        if line.trim() == "---" {
            body_start = idx;
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            fields.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if body_start == 0 {
        return None;
    }
    let body = text
        .lines()
        .skip(body_start)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let get = |k: &str| fields.get(k).map(|s| unquote(s)).unwrap_or_default();
    Some(Route {
        id: get("id"),
        problem_sig: get("problem_sig"),
        task_type: get("task_type"),
        stack: parse_list(&get("stack")),
        tool_version: get("tool_version"),
        persona: parse_list(&get("persona")),
        scope: {
            let s = get("scope");
            if s.is_empty() {
                "project".into()
            } else {
                s
            }
        },
        source: {
            let s = get("source");
            if s.is_empty() {
                "manual".into()
            } else {
                s
            }
        },
        status: {
            let s = get("status");
            if s.is_empty() {
                "draft".into()
            } else {
                s
            }
        },
        verify_cmd: get("verify_cmd"),
        merged_from: parse_list(&get("merged_from")),
        merged_into: {
            let s = get("merged_into");
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        },
        pinned: parse_bool(&get("pinned")),
        confidence: get("confidence")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0.0, 1.0))
            .unwrap_or(0.5),
        created_at: get("created_at"),
        updated_at: get("updated_at"),
        body,
        score: 0.0,
    })
}

fn path_to_markdown(p: &KnowledgePath) -> String {
    format!(
        "---\nid: {}\ntitle: {}\ntask_type: {}\nstack: [{}]\nroute_ids: [{}]\nversion: {}\ncreated_at: {}\n---\n\n{}\n",
        p.id,
        quote(&sanitize_single_line(&p.title)),
        p.task_type,
        p.stack.join(", "),
        p.route_ids.join(", "),
        p.version,
        p.created_at,
        p.body
    )
}

#[allow(dead_code)]
fn parse_path_markdown(text: &str) -> Option<KnowledgePath> {
    let mut fields = std::collections::HashMap::new();
    let mut body_start = 0usize;
    let mut idx = 1usize;
    if text.lines().next()?.trim() != "---" {
        return None;
    }
    for line in text.lines().skip(1) {
        idx += 1;
        if line.trim() == "---" {
            body_start = idx;
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            fields.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if body_start == 0 {
        return None;
    }
    let body = text
        .lines()
        .skip(body_start)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let get = |k: &str| fields.get(k).map(|s| unquote(s)).unwrap_or_default();
    Some(KnowledgePath {
        id: get("id"),
        title: get("title"),
        task_type: get("task_type"),
        stack: parse_list(&get("stack")),
        route_ids: parse_list(&get("route_ids")),
        version: get("version").parse().unwrap_or(1),
        created_at: get("created_at"),
        body,
    })
}

fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VaultKind {
    Route,
    Path,
}

fn parse_vault_path(path: &str) -> Result<(VaultKind, String), StoreError> {
    let (kind, rest) = if let Some(rest) = path.strip_prefix("routes/") {
        (VaultKind::Route, rest)
    } else if let Some(rest) = path.strip_prefix("paths/") {
        (VaultKind::Path, rest)
    } else {
        return Err(StoreError::Validation(format!(
            "vault path must be under routes/ or paths/: {path}"
        )));
    };
    let id = rest
        .strip_suffix(".md")
        .ok_or_else(|| StoreError::Validation(format!("vault path must end with .md: {path}")))?;
    if !is_safe_id(id) || path.contains('\\') || path.contains("..") {
        return Err(StoreError::Validation(format!("unsafe vault path: {path}")));
    }
    Ok((kind, id.to_string()))
}

fn push_vault_payload(
    files: &mut Vec<VaultFileEntry>,
    payloads: &mut Vec<(String, Vec<u8>)>,
    total: &mut usize,
    path: String,
    bytes: Vec<u8>,
) -> Result<(), StoreError> {
    if files.len() >= VAULT_MAX_FILES {
        return Err(StoreError::Validation(format!(
            "vault exceeds max file count ({VAULT_MAX_FILES})"
        )));
    }
    if bytes.len() > VAULT_MAX_FILE_BYTES {
        return Err(StoreError::Validation(format!(
            "vault file too large: {path}"
        )));
    }
    *total = total.saturating_add(bytes.len());
    if *total > VAULT_MAX_TOTAL_BYTES {
        return Err(StoreError::Validation(
            "vault exceeds total size limit".into(),
        ));
    }
    let sha256 = sha256_hex(&bytes);
    files.push(VaultFileEntry {
        path: path.clone(),
        sha256,
        size: bytes.len() as u64,
    });
    payloads.push((path, bytes));
    Ok(())
}

fn ensure_column(conn: &Connection, table: &str, column: &str, decl: &str) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(());
        }
    }
    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))?;
    Ok(())
}

impl Store {
    pub fn open(repo_root: impl AsRef<Path>) -> Result<Self, StoreError> {
        let root = repo_root.as_ref().to_path_buf();
        let base = root.join(".smarttoken");
        fs::create_dir_all(base.join("routes"))?;
        fs::create_dir_all(base.join("paths"))?;
        fs::create_dir_all(base.join("data"))?;
        fs::create_dir_all(base.join("rules"))?;
        let conn = Connection::open(base.join("data").join("smarttoken.db"))?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=5000;
             PRAGMA temp_store=MEMORY;
             PRAGMA cache_size=-8000;
             PRAGMA mmap_size=268435456;
             CREATE TABLE IF NOT EXISTS routes(
               id TEXT PRIMARY KEY, problem_sig TEXT NOT NULL, task_type TEXT, stack TEXT,
               tool_version TEXT, persona TEXT, scope TEXT, source TEXT, status TEXT,
               verify_cmd TEXT, merged_from TEXT, merged_into TEXT, pinned INTEGER,
               confidence REAL NOT NULL DEFAULT 0.5,
               created_at TEXT, updated_at TEXT, body TEXT
             );
             CREATE TABLE IF NOT EXISTS route_events(
               id INTEGER PRIMARY KEY AUTOINCREMENT, route_id TEXT NOT NULL, kind TEXT NOT NULL,
               persona TEXT, evidence TEXT, created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS paths(
               id TEXT PRIMARY KEY, title TEXT, task_type TEXT, stack TEXT, route_ids TEXT,
               version INTEGER, created_at TEXT, body TEXT
             );
             CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE IF NOT EXISTS route_vec(
               route_id TEXT PRIMARY KEY,
               vec BLOB NOT NULL,
               content_hash TEXT,
               embed_model TEXT,
               embed_dims INTEGER
             );
             CREATE TABLE IF NOT EXISTS recall_log(
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               query TEXT NOT NULL,
               persona TEXT,
               tokens_used INTEGER NOT NULL,
               budget_tokens INTEGER NOT NULL,
               hits INTEGER NOT NULL,
               candidates INTEGER NOT NULL,
               baseline_tokens INTEGER NOT NULL,
               latency_us INTEGER NOT NULL,
               prefilter_candidates INTEGER,
               top_route TEXT,
               cache_hit INTEGER NOT NULL DEFAULT 0,
               created_at TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS eval_run(
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               ran_at TEXT NOT NULL,
               cases INTEGER NOT NULL,
               passed INTEGER NOT NULL,
               pass_rate REAL NOT NULL,
               mean_precision_at_k REAL NOT NULL,
               mean_recall_at_k REAL NOT NULL,
               mrr REAL NOT NULL,
               pass_at_k REAL NOT NULL,
               pass_pow_k REAL NOT NULL,
               latency_p50_ms REAL NOT NULL,
               latency_p95_ms REAL NOT NULL,
               gate_passed INTEGER NOT NULL DEFAULT 1
             );
             CREATE INDEX IF NOT EXISTS idx_recall_log_created ON recall_log(created_at);
             CREATE INDEX IF NOT EXISTS idx_route_events_route_kind_created
               ON route_events(route_id, kind, created_at);
             CREATE INDEX IF NOT EXISTS idx_routes_status_updated
               ON routes(status, updated_at DESC);
             CREATE INDEX IF NOT EXISTS idx_routes_updated ON routes(updated_at DESC);
             CREATE VIRTUAL TABLE IF NOT EXISTS routes_fts USING fts5(id UNINDEXED, problem_sig, body, stack);",
        )?;
        // Forward migrations for databases created by older versions.
        ensure_column(&conn, "routes", "confidence", "REAL NOT NULL DEFAULT 0.5")?;
        ensure_column(&conn, "route_vec", "content_hash", "TEXT")?;
        ensure_column(&conn, "route_vec", "embed_model", "TEXT")?;
        ensure_column(&conn, "route_vec", "embed_dims", "INTEGER")?;
        ensure_column(&conn, "recall_log", "prefilter_candidates", "INTEGER")?;
        ensure_column(&conn, "recall_log", "top_route", "TEXT")?;
        ensure_column(
            &conn,
            "recall_log",
            "cache_hit",
            "INTEGER NOT NULL DEFAULT 0",
        )?;
        let store = Store { root, conn };
        store.rebuild_from_disk()?;
        Ok(store)
    }

    pub fn smarttoken_dir(&self) -> PathBuf {
        self.root.join(".smarttoken")
    }

    pub fn routes_dir(&self) -> PathBuf {
        self.smarttoken_dir().join("routes")
    }

    pub fn paths_dir(&self) -> PathBuf {
        self.smarttoken_dir().join("paths")
    }

    fn write_route_file(&self, r: &Route) -> Result<(), StoreError> {
        fs::write(
            self.routes_dir().join(format!("{}.md", r.id)),
            route_to_markdown(r),
        )?;
        Ok(())
    }

    /// FTS row payload. Includes non-body metadata so lexical prefilter covers
    /// the same fields as `route_text` (minus body/stack stored separately).
    fn fts_problem_text(r: &Route) -> String {
        format!(
            "{} {} {} {}",
            r.problem_sig,
            r.task_type,
            r.persona.join(" "),
            r.tool_version
        )
    }

    fn embed_route_text(r: &Route) -> String {
        format!(
            "{} {} {} {} {}",
            r.problem_sig,
            r.task_type,
            r.stack.join(" "),
            r.persona.join(" "),
            r.body
        )
    }

    fn upsert_route(&self, r: &Route) -> Result<(), StoreError> {
        self.upsert_route_content(r, None)
    }

    /// Upsert route metadata, FTS row, vector, content hash and embedding model.
    /// `markdown_override` lets disk rebuild hash the exact file bytes it read.
    fn upsert_route_content(
        &self,
        r: &Route,
        markdown_override: Option<&str>,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO routes(id,problem_sig,task_type,stack,tool_version,persona,scope,source,status,verify_cmd,merged_from,merged_into,pinned,confidence,created_at,updated_at,body)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(id) DO UPDATE SET problem_sig=excluded.problem_sig, task_type=excluded.task_type, stack=excluded.stack,
               tool_version=excluded.tool_version, persona=excluded.persona, scope=excluded.scope, source=excluded.source,
               status=excluded.status, verify_cmd=excluded.verify_cmd, merged_from=excluded.merged_from,
               merged_into=excluded.merged_into, pinned=excluded.pinned, confidence=excluded.confidence,
               updated_at=excluded.updated_at, body=excluded.body",
            params![
                r.id, r.problem_sig, r.task_type, r.stack.join(","), r.tool_version, r.persona.join(","),
                r.scope, r.source, r.status, r.verify_cmd, r.merged_from.join(","), r.merged_into,
                if r.pinned { 1 } else { 0 }, r.confidence.clamp(0.0, 1.0),
                r.created_at, r.updated_at, r.body
            ],
        )?;
        self.conn
            .execute("DELETE FROM routes_fts WHERE id = ?1", params![r.id])?;
        self.conn.execute(
            "INSERT INTO routes_fts(id, problem_sig, body, stack) VALUES(?1,?2,?3,?4)",
            params![r.id, Self::fts_problem_text(r), r.body, r.stack.join(" ")],
        )?;
        let vec = crate::embedding::embed_text(&Self::embed_route_text(r));
        let markdown = markdown_override
            .map(|s| s.to_string())
            .unwrap_or_else(|| route_to_markdown(r));
        let content_hash = sha256_hex(markdown.as_bytes());
        self.conn.execute(
            "INSERT INTO route_vec(route_id, vec, content_hash, embed_model, embed_dims)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(route_id) DO UPDATE SET vec=excluded.vec,
               content_hash=excluded.content_hash, embed_model=excluded.embed_model,
               embed_dims=excluded.embed_dims",
            params![
                r.id,
                crate::embedding::to_bytes(&vec),
                content_hash,
                EMBED_MODEL_ID,
                EMBED_DIMS
            ],
        )?;
        Ok(())
    }

    pub fn embeddings(&self) -> Result<std::collections::HashMap<String, Vec<f32>>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT route_id, vec FROM route_vec")?;
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((id, crate::embedding::from_bytes(&blob)))
        })?;
        let mut out = std::collections::HashMap::new();
        for r in rows {
            let (id, v) = r?;
            out.insert(id, v);
        }
        Ok(out)
    }

    pub fn save_route(&self, r: &Route) -> Result<Route, StoreError> {
        if let Some(pat) = scan_secrets(&format!("{} {} {}", r.problem_sig, r.body, r.verify_cmd)) {
            return Err(StoreError::Validation(format!(
                "secret pattern detected: {pat}"
            )));
        }
        self.write_route_file(r)?;
        self.upsert_route(r)?;
        Ok(r.clone())
    }

    pub fn add_route(&self, d: RouteDraft) -> Result<Route, StoreError> {
        if d.problem_sig.trim().is_empty() {
            return Err(StoreError::Validation("problem_sig is required".into()));
        }
        let ts = now();
        let route = Route {
            id: new_id("rt"),
            problem_sig: d.problem_sig.trim().to_string(),
            task_type: if d.task_type.trim().is_empty() {
                "general".into()
            } else {
                d.task_type.trim().to_string()
            },
            stack: d.stack,
            tool_version: d.tool_version,
            persona: if d.persona.is_empty() {
                vec!["coder".into()]
            } else {
                d.persona
            },
            scope: if d.scope.trim().is_empty() {
                "project".into()
            } else {
                d.scope
            },
            source: if d.source.trim().is_empty() {
                "manual".into()
            } else {
                d.source
            },
            status: "draft".into(),
            verify_cmd: d.verify_cmd,
            merged_from: vec![],
            merged_into: None,
            pinned: false,
            created_at: ts.clone(),
            updated_at: ts,
            body: if d.body.trim().is_empty() {
                "## Gejala\n\n## Langkah\n1. \n\n## Verifikasi\n\n## Jebakan\n\n## Bukti\n".into()
            } else {
                d.body
            },
            score: 0.0,
            confidence: 0.5,
        };
        self.save_route(&route)
    }

    fn row_to_route(row: &rusqlite::Row<'_>) -> rusqlite::Result<Route> {
        let stack: String = row.get(3)?;
        let persona: String = row.get(5)?;
        let merged_from: String = row.get(10)?;
        Ok(Route {
            id: row.get(0)?,
            problem_sig: row.get(1)?,
            task_type: row.get(2)?,
            stack: stack
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect(),
            tool_version: row.get(4)?,
            persona: persona
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect(),
            scope: row.get(6)?,
            source: row.get(7)?,
            status: row.get(8)?,
            verify_cmd: row.get(9)?,
            merged_from: merged_from
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect(),
            merged_into: row.get(11)?,
            pinned: row.get::<_, i64>(12)? != 0,
            created_at: row.get(13)?,
            updated_at: row.get(14)?,
            body: row.get(15)?,
            score: 0.0,
            confidence: row
                .get::<_, Option<f64>>(16)?
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0.0, 1.0))
                .unwrap_or(0.5),
        })
    }

    const ROUTE_COLUMNS: &'static str = "id,problem_sig,task_type,stack,tool_version,persona,scope,source,status,verify_cmd,merged_from,merged_into,pinned,created_at,updated_at,body,confidence";

    pub fn get_route(&self, id: &str) -> Result<Option<Route>, StoreError> {
        let sql = format!("SELECT {} FROM routes WHERE id=?1", Self::ROUTE_COLUMNS);
        let mut stmt = self.conn.prepare(&sql)?;
        let r = stmt.query_row(params![id], Self::row_to_route).optional()?;
        Ok(r)
    }

    pub fn list_routes(&self) -> Result<Vec<Route>, StoreError> {
        let sql = format!(
            "SELECT {} FROM routes ORDER BY updated_at DESC",
            Self::ROUTE_COLUMNS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_route)?;
        let mut out = vec![];
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Load only the routes whose ids are given, in chunks to stay under
    /// SQLite's bound-parameter limit.
    pub fn routes_by_ids(&self, ids: &[String]) -> Result<Vec<Route>, StoreError> {
        let mut out = vec![];
        for chunk in ids.chunks(400) {
            if chunk.is_empty() {
                continue;
            }
            let placeholders = vec!["?"; chunk.len()].join(",");
            let sql = format!(
                "SELECT {} FROM routes WHERE id IN ({placeholders})",
                Self::ROUTE_COLUMNS
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let rows =
                stmt.query_map(rusqlite::params_from_iter(chunk.iter()), Self::row_to_route)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Token baseline across active routes computed inside SQLite so recall
    /// does not have to load every route body when a prefilter is active.
    pub fn baseline_tokens(&self) -> Result<usize, StoreError> {
        let total: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(
                (length(COALESCE(problem_sig,'')) + length(COALESCE(task_type,''))
                 + length(COALESCE(stack,'')) + length(COALESCE(persona,''))
                 + length(COALESCE(tool_version,'')) + length(COALESCE(body,'')) + 5) / 4 + 16
             ), 0)
             FROM routes WHERE COALESCE(status,'') != 'archived'",
            [],
            |r| r.get(0),
        )?;
        Ok(total.max(0) as usize)
    }

    /// Whether a disk file can skip re-embedding: content hash and embedding
    /// model/dimensions both match what is already stored.
    fn route_is_current(&self, route_id: &str, content_hash: &str) -> Result<bool, StoreError> {
        let stored: Option<(Option<String>, Option<String>, Option<i64>)> = self
            .conn
            .query_row(
                "SELECT content_hash, embed_model, embed_dims FROM route_vec WHERE route_id=?1",
                params![route_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(matches!(
            stored,
            Some((Some(h), Some(m), Some(d)))
                if h == content_hash && m == EMBED_MODEL_ID && d == EMBED_DIMS
        ))
    }

    pub fn rebuild_from_disk(&self) -> Result<usize, StoreError> {
        let mut count = 0;
        if let Ok(entries) = fs::read_dir(self.routes_dir()) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("md") {
                    continue;
                }
                if p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.starts_with('_'))
                    .unwrap_or(false)
                {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(&p) {
                    if let Some(r) = parse_route_markdown(&text) {
                        if !r.id.is_empty() {
                            let hash = sha256_hex(text.as_bytes());
                            if self.route_is_current(&r.id, &hash)? {
                                continue;
                            }
                            self.upsert_route_content(&r, Some(&text))?;
                            count += 1;
                        }
                    }
                }
            }
        }
        Ok(count)
    }

    pub fn events_for(&self, route_id: &str) -> Result<Vec<Event>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT id,route_id,kind,persona,evidence,created_at FROM route_events WHERE route_id=?1 ORDER BY id DESC")?;
        let rows = stmt.query_map(params![route_id], |row| {
            Ok(Event {
                id: row.get(0)?,
                route_id: row.get(1)?,
                kind: row.get(2)?,
                persona: row.get(3)?,
                evidence: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        let mut out = vec![];
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// One aggregate query for ok/fail counts and the latest success timestamp
    /// per route, replacing the per-candidate N+1 queries in recall.
    pub fn outcome_stats(
        &self,
    ) -> Result<std::collections::HashMap<String, RouteStats>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT e.route_id,
                    SUM(CASE WHEN e.kind IN ('verify','verified','ok') THEN 1 ELSE 0 END),
                    SUM(CASE WHEN e.kind IN ('fail','failed') THEN 1 ELSE 0 END),
                    (SELECT e2.created_at FROM route_events e2
                      WHERE e2.route_id = e.route_id
                        AND e2.kind IN ('verify','verified','ok')
                      ORDER BY e2.id DESC LIMIT 1)
             FROM route_events e
             GROUP BY e.route_id",
        )?;
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let ok: i64 = row.get(1)?;
            let fail: i64 = row.get(2)?;
            let last: Option<String> = row.get(3)?;
            Ok((
                id,
                RouteStats {
                    ok: ok.max(0) as u32,
                    fail: fail.max(0) as u32,
                    last_success_at: last,
                },
            ))
        })?;
        let mut out = std::collections::HashMap::new();
        for r in rows {
            let (id, stats) = r?;
            out.insert(id, stats);
        }
        Ok(out)
    }

    pub fn outcome_counts(&self, route_id: &str) -> Result<(u32, u32), StoreError> {
        let ok: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM route_events WHERE route_id=?1 AND kind IN ('verify','verified','ok')",
            params![route_id], |r| r.get(0))?;
        let fail: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM route_events WHERE route_id=?1 AND kind IN ('fail','failed')",
            params![route_id],
            |r| r.get(0),
        )?;
        Ok((ok.max(0) as u32, fail.max(0) as u32))
    }

    pub fn last_success_at(&self, route_id: &str) -> Result<Option<String>, StoreError> {
        let s: Option<String> = self.conn.query_row(
            "SELECT created_at FROM route_events WHERE route_id=?1 AND kind IN ('verify','verified','ok') ORDER BY id DESC LIMIT 1",
            params![route_id], |r| r.get(0)).optional()?;
        Ok(s)
    }

    pub fn record_event(
        &self,
        route_id: &str,
        kind: &str,
        persona: Option<&str>,
        evidence: &str,
    ) -> Result<Event, StoreError> {
        let kind = kind.to_lowercase();
        let allowed = [
            "verify", "verified", "ok", "fail", "failed", "testing", "stale", "archive",
            "archived", "pin",
        ];
        if !allowed.contains(&kind.as_str()) {
            return Err(StoreError::Validation(format!(
                "unknown event kind: {kind}"
            )));
        }
        let mut route = self
            .get_route(route_id)?
            .ok_or_else(|| StoreError::Validation(format!("route not found: {route_id}")))?;
        let is_verify = matches!(kind.as_str(), "verify" | "verified" | "ok");
        if is_verify && evidence.trim().is_empty() {
            return Err(StoreError::Validation(
                "evidence is required to verify a route".into(),
            ));
        }
        if let Some(pat) = scan_secrets(evidence) {
            return Err(StoreError::Validation(format!(
                "secret pattern detected in evidence: {pat}"
            )));
        }
        let ts = now();
        self.conn.execute(
            "INSERT INTO route_events(route_id, kind, persona, evidence, created_at) VALUES(?1,?2,?3,?4,?5)",
            params![route_id, kind, persona, evidence, ts],
        )?;
        match kind.as_str() {
            "verify" | "verified" | "ok" => route.status = "verified".into(),
            "fail" | "failed" => {
                if route.status == "verified" {
                    route.status = "testing".into();
                }
            }
            "testing" => {
                if route.status == "draft" {
                    route.status = "testing".into();
                }
            }
            "stale" => route.status = "stale".into(),
            "archive" | "archived" => route.status = "archived".into(),
            "pin" => route.pinned = true,
            _ => {}
        }
        let stats = self.outcome_stats()?;
        route.confidence = compute_confidence(stats.get(route_id), &route, Utc::now());
        route.updated_at = ts.clone();
        self.save_route(&route)?;
        let id = self.conn.last_insert_rowid();
        Ok(Event {
            id,
            route_id: route_id.to_string(),
            kind,
            persona: persona.map(|s| s.to_string()),
            evidence: evidence.to_string(),
            created_at: ts,
        })
    }

    pub fn save_path(&self, p: &KnowledgePath) -> Result<KnowledgePath, StoreError> {
        fs::write(
            self.paths_dir().join(format!("{}.md", p.id)),
            path_to_markdown(p),
        )?;
        self.conn.execute(
            "INSERT INTO paths(id,title,task_type,stack,route_ids,version,created_at,body) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET title=excluded.title, task_type=excluded.task_type, stack=excluded.stack,
               route_ids=excluded.route_ids, version=excluded.version, body=excluded.body",
            params![p.id, p.title, p.task_type, p.stack.join(","), p.route_ids.join(","), p.version, p.created_at, p.body],
        )?;
        Ok(p.clone())
    }

    pub fn list_paths(&self) -> Result<Vec<KnowledgePath>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT id,title,task_type,stack,route_ids,version,created_at,body FROM paths ORDER BY created_at DESC")?;
        let rows = stmt.query_map([], |row| {
            let stack: String = row.get(3)?;
            let ids: String = row.get(4)?;
            Ok(KnowledgePath {
                id: row.get(0)?,
                title: row.get(1)?,
                task_type: row.get(2)?,
                stack: stack
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect(),
                route_ids: ids
                    .split(',')
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .collect(),
                version: row.get(5)?,
                created_at: row.get(6)?,
                body: row.get(7)?,
            })
        })?;
        let mut out = vec![];
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn record_eval_run(&self, rec: &EvalRunRecord) -> Result<EvalRun, StoreError> {
        let ran_at = now();
        self.conn.execute(
            "INSERT INTO eval_run(ran_at, cases, passed, pass_rate, mean_precision_at_k,
                mean_recall_at_k, mrr, pass_at_k, pass_pow_k, latency_p50_ms, latency_p95_ms,
                gate_passed)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                ran_at,
                rec.cases as i64,
                rec.passed as i64,
                rec.pass_rate,
                rec.mean_precision_at_k,
                rec.mean_recall_at_k,
                rec.mrr,
                rec.pass_at_k,
                rec.pass_pow_k,
                rec.latency_p50_ms,
                rec.latency_p95_ms,
                if rec.gate_passed { 1 } else { 0 },
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(EvalRun {
            id,
            ran_at,
            cases: rec.cases,
            passed: rec.passed,
            pass_rate: rec.pass_rate,
            mean_precision_at_k: rec.mean_precision_at_k,
            mean_recall_at_k: rec.mean_recall_at_k,
            mrr: rec.mrr,
            pass_at_k: rec.pass_at_k,
            pass_pow_k: rec.pass_pow_k,
            latency_p50_ms: rec.latency_p50_ms,
            latency_p95_ms: rec.latency_p95_ms,
            gate_passed: rec.gate_passed,
        })
    }

    /// Bounded eval run history, newest first.
    pub fn eval_history(&self, limit: usize) -> Result<Vec<EvalRun>, StoreError> {
        let limit = limit.clamp(1, 100) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT id, ran_at, cases, passed, pass_rate, mean_precision_at_k,
                    mean_recall_at_k, mrr, pass_at_k, pass_pow_k, latency_p50_ms,
                    latency_p95_ms, gate_passed
             FROM eval_run ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(EvalRun {
                id: row.get(0)?,
                ran_at: row.get(1)?,
                cases: row.get::<_, i64>(2)?.max(0) as usize,
                passed: row.get::<_, i64>(3)?.max(0) as usize,
                pass_rate: row.get(4)?,
                mean_precision_at_k: row.get(5)?,
                mean_recall_at_k: row.get(6)?,
                mrr: row.get(7)?,
                pass_at_k: row.get(8)?,
                pass_pow_k: row.get(9)?,
                latency_p50_ms: row.get(10)?,
                latency_p95_ms: row.get(11)?,
                gate_passed: row.get::<_, i64>(12)? != 0,
            })
        })?;
        let mut out = vec![];
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Runtime automation pause flag persisted in `meta`. Hooks, proxy and
    /// MCP retrieval treat a paused store as fail-open/empty; data stays intact.
    pub fn is_paused(&self) -> Result<bool, StoreError> {
        let value: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key='runtime_paused'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(matches!(value.as_deref(), Some("1") | Some("true")))
    }

    pub fn set_paused(&self, paused: bool) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO meta(key, value) VALUES('runtime_paused', ?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![if paused { "1" } else { "0" }],
        )?;
        Ok(())
    }

    /// Retention prune for local recall telemetry. Returns rows removed.
    pub fn prune_recall_log(&self, keep_days: i64) -> Result<usize, StoreError> {
        let keep_days = keep_days.clamp(1, 3650);
        let cutoff = (Utc::now() - chrono::Duration::days(keep_days)).to_rfc3339();
        let removed = self.conn.execute(
            "DELETE FROM recall_log WHERE created_at < ?1",
            params![cutoff],
        )?;
        Ok(removed)
    }

    /// Keep only the newest `keep` eval runs. Returns rows removed.
    pub fn prune_eval_runs(&self, keep: usize) -> Result<usize, StoreError> {
        let keep = keep.clamp(1, 1000) as i64;
        let removed = self.conn.execute(
            "DELETE FROM eval_run WHERE id NOT IN
               (SELECT id FROM eval_run ORDER BY id DESC LIMIT ?1)",
            params![keep],
        )?;
        Ok(removed)
    }

    /// Prune recall telemetry older than `keep_days` and keep at most 100 eval runs.
    pub fn prune_telemetry(&self, keep_days: i64) -> Result<(usize, usize), StoreError> {
        let recalls = self.prune_recall_log(keep_days)?;
        let evals = self.prune_eval_runs(100)?;
        Ok((recalls, evals))
    }

    // ------------------------------------------------ Route confidence/lifecycle ---

    pub fn confidence_for(&self, route_id: &str, now: DateTime<Utc>) -> Result<f64, StoreError> {
        let route = self
            .get_route(route_id)?
            .ok_or_else(|| StoreError::Validation(format!("route not found: {route_id}")))?;
        let stats = self.outcome_stats()?;
        Ok(compute_confidence(stats.get(route_id), &route, now))
    }

    fn route_has_verify_evidence(&self, route_id: &str) -> Result<bool, StoreError> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM route_events
             WHERE route_id=?1 AND kind IN ('verify','verified','ok') AND TRIM(evidence) != ''",
            params![route_id],
            |r| r.get(0),
        )?;
        Ok(count > 0)
    }

    fn verified_evidence_ids(&self) -> Result<std::collections::HashSet<String>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT route_id FROM route_events
             WHERE kind IN ('verify','verified','ok') AND TRIM(evidence) != ''",
        )?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = std::collections::HashSet::new();
        for r in rows {
            out.insert(r?);
        }
        Ok(out)
    }

    /// Promote a route to verified only when a non-empty verify/ok event
    /// exists. Never promotes on confidence or status alone.
    pub fn promote_route(&self, route_id: &str, now: DateTime<Utc>) -> Result<Route, StoreError> {
        let mut route = self
            .get_route(route_id)?
            .ok_or_else(|| StoreError::Validation(format!("route not found: {route_id}")))?;
        if route.status == "archived" {
            return Err(StoreError::Validation(
                "archived route must be restored before promotion".into(),
            ));
        }
        if !self.route_has_verify_evidence(route_id)? {
            return Err(StoreError::Validation(
                "cannot promote route without verify evidence".into(),
            ));
        }
        let stats = self.outcome_stats()?;
        route.confidence = compute_confidence(stats.get(route_id), &route, now);
        route.status = "verified".into();
        route.updated_at = now.to_rfc3339();
        self.save_route(&route)
    }

    /// Propose (and optionally apply) reversible cleanup of low-confidence
    /// routes. Drafts archive; other statuses become stale. Never hard deletes.
    pub fn prune_routes(
        &self,
        now: DateTime<Utc>,
        threshold: f64,
        apply: bool,
    ) -> Result<PruneReport, StoreError> {
        let threshold = threshold.clamp(0.0, 1.0);
        let routes = self.list_routes()?;
        let stats = self.outcome_stats()?;
        let active: Vec<Route> = routes
            .into_iter()
            .filter(|r| r.status != "archived")
            .collect();
        let mut candidates = vec![];
        for r in &active {
            let confidence = compute_confidence(stats.get(&r.id), r, now);
            if confidence < threshold {
                let to = if r.status == "draft" {
                    "archived"
                } else {
                    "stale"
                };
                candidates.push(LifecycleChange {
                    id: r.id.clone(),
                    from: r.status.clone(),
                    to: to.to_string(),
                    confidence,
                });
            }
        }
        if apply {
            for c in &candidates {
                let kind = if c.to == "archived" {
                    "archive"
                } else {
                    "stale"
                };
                let evidence = format!(
                    "pruned: confidence {:.3} below threshold {:.3}",
                    c.confidence, threshold
                );
                self.record_event(&c.id, kind, None, &evidence)?;
            }
        }
        Ok(PruneReport {
            threshold,
            applied: apply,
            kept: active.len().saturating_sub(candidates.len()),
            candidates,
        })
    }

    /// Recompute decayed confidence for active routes and apply deterministic
    /// lifecycle transitions: verified routes below 0.45 become stale; testing
    /// routes at/above 0.75 with verify evidence become verified.
    pub fn evolve_routes(&self, now: DateTime<Utc>) -> Result<EvolveReport, StoreError> {
        let routes = self.list_routes()?;
        let stats = self.outcome_stats()?;
        let evidence_ids = self.verified_evidence_ids()?;
        let mut checked = 0usize;
        let mut transitions = vec![];
        for mut route in routes {
            if route.status == "archived" {
                continue;
            }
            checked += 1;
            let from = route.status.clone();
            let confidence = compute_confidence(stats.get(&route.id), &route, now);
            let mut to = from.clone();
            match from.as_str() {
                "verified" if confidence < EVOLVE_STALE_BELOW => to = "stale".into(),
                "testing"
                    if confidence + 1e-9 >= EVOLVE_VERIFY_AT_LEAST
                        && evidence_ids.contains(&route.id) =>
                {
                    to = "verified".into()
                }
                _ => {}
            }
            let changed_status = to != from;
            let changed_conf = (route.confidence - confidence).abs() > 1e-9;
            if changed_status || changed_conf {
                route.confidence = confidence;
                if changed_status {
                    route.status = to.clone();
                    route.updated_at = now.to_rfc3339();
                    transitions.push(LifecycleChange {
                        id: route.id.clone(),
                        from,
                        to,
                        confidence,
                    });
                }
                self.save_route(&route)?;
            }
        }
        Ok(EvolveReport {
            checked,
            transitions,
        })
    }

    // ------------------------------------------------------- Portable vault ---

    pub fn export_vault(
        &self,
        out_dir: &Path,
        filter: &VaultFilter,
    ) -> Result<VaultManifest, StoreError> {
        if out_dir.join("manifest.json").exists() {
            return Err(StoreError::Validation(
                "vault destination already contains manifest.json".into(),
            ));
        }
        let status_filter = filter
            .status
            .as_deref()
            .filter(|s| !s.is_empty() && *s != "all");
        let scope_filter = filter
            .scope
            .as_deref()
            .filter(|s| !s.is_empty() && *s != "all");
        let filtered = status_filter.is_some() || scope_filter.is_some();
        let routes: Vec<Route> = self
            .list_routes()?
            .into_iter()
            .filter(|r| status_filter.map(|s| r.status == s).unwrap_or(true))
            .filter(|r| scope_filter.map(|s| r.scope == s).unwrap_or(true))
            .collect();
        let route_ids: std::collections::HashSet<&str> =
            routes.iter().map(|r| r.id.as_str()).collect();
        let paths: Vec<KnowledgePath> = self
            .list_paths()?
            .into_iter()
            .filter(|p| !filtered || p.route_ids.iter().all(|id| route_ids.contains(id.as_str())))
            .collect();

        let mut files: Vec<VaultFileEntry> = vec![];
        let mut payloads: Vec<(String, Vec<u8>)> = vec![];
        let mut total = 0usize;
        for r in &routes {
            if !is_safe_id(&r.id) {
                return Err(StoreError::Validation(format!(
                    "unsafe route id for vault export: {}",
                    r.id
                )));
            }
            let rel = format!("routes/{}.md", r.id);
            let bytes = route_to_markdown(r).into_bytes();
            push_vault_payload(&mut files, &mut payloads, &mut total, rel, bytes)?;
        }
        for p in &paths {
            if !is_safe_id(&p.id) {
                return Err(StoreError::Validation(format!(
                    "unsafe path id for vault export: {}",
                    p.id
                )));
            }
            let rel = format!("paths/{}.md", p.id);
            let bytes = path_to_markdown(p).into_bytes();
            push_vault_payload(&mut files, &mut payloads, &mut total, rel, bytes)?;
        }
        if files.len() > VAULT_MAX_FILES {
            return Err(StoreError::Validation(format!(
                "vault exceeds max file count ({VAULT_MAX_FILES})"
            )));
        }
        let manifest = VaultManifest {
            format: VAULT_FORMAT.to_string(),
            version: VAULT_VERSION,
            exported_at: now(),
            routes: routes.len(),
            paths: paths.len(),
            files,
        };
        fs::create_dir_all(out_dir.join("routes"))?;
        fs::create_dir_all(out_dir.join("paths"))?;
        for (rel, bytes) in &payloads {
            let dest = out_dir.join(rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(dest, bytes)?;
        }
        let manifest_json =
            serde_json::to_string_pretty(&manifest).map_err(|e| StoreError::Io(e.to_string()))?;
        fs::write(out_dir.join("manifest.json"), manifest_json)?;
        Ok(manifest)
    }

    /// Validate a vault bundle completely (manifest, hashes, secrets, bounds)
    /// before writing anything into the store. Existing ids are skipped unless
    /// `overwrite` is true; nothing is ever deleted.
    pub fn import_vault(
        &self,
        in_dir: &Path,
        overwrite: bool,
    ) -> Result<VaultImportReport, StoreError> {
        let manifest_path = in_dir.join("manifest.json");
        let meta = fs::metadata(&manifest_path)
            .map_err(|e| StoreError::Validation(format!("vault manifest missing: {e}")))?;
        if meta.len() as usize > VAULT_MAX_FILE_BYTES {
            return Err(StoreError::Validation("vault manifest too large".into()));
        }
        let manifest_text = fs::read_to_string(&manifest_path)
            .map_err(|e| StoreError::Validation(format!("vault manifest unreadable: {e}")))?;
        if let Some(pat) = scan_secrets(&manifest_text) {
            return Err(StoreError::Validation(format!(
                "secret pattern detected in vault manifest: {pat}"
            )));
        }
        let manifest: VaultManifest = serde_json::from_str(&manifest_text)
            .map_err(|e| StoreError::Validation(format!("invalid vault manifest: {e}")))?;
        if manifest.format != VAULT_FORMAT {
            return Err(StoreError::Validation(format!(
                "unsupported vault format: {}",
                manifest.format
            )));
        }
        if manifest.version != VAULT_VERSION {
            return Err(StoreError::Validation(format!(
                "unsupported vault version: {}",
                manifest.version
            )));
        }
        if manifest.files.len() > VAULT_MAX_FILES {
            return Err(StoreError::Validation(format!(
                "vault has too many files: {}",
                manifest.files.len()
            )));
        }
        let mut seen = std::collections::HashSet::new();
        let mut declared_total = 0usize;
        for entry in &manifest.files {
            if !seen.insert(entry.path.clone()) {
                return Err(StoreError::Validation(format!(
                    "duplicate vault file path: {}",
                    entry.path
                )));
            }
            let _ = parse_vault_path(&entry.path)?;
            let size = usize::try_from(entry.size).map_err(|_| {
                StoreError::Validation(format!("vault file size overflow: {}", entry.path))
            })?;
            if size > VAULT_MAX_FILE_BYTES {
                return Err(StoreError::Validation(format!(
                    "vault file too large: {}",
                    entry.path
                )));
            }
            declared_total = declared_total.saturating_add(size);
            if declared_total > VAULT_MAX_TOTAL_BYTES {
                return Err(StoreError::Validation(
                    "vault exceeds total size limit".into(),
                ));
            }
            if entry.sha256.len() != 64 || !entry.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(StoreError::Validation(format!(
                    "invalid sha256 for {}",
                    entry.path
                )));
            }
        }

        // Phase 1: read and verify everything; abort before any write.
        let mut routes: Vec<Route> = vec![];
        let mut paths: Vec<KnowledgePath> = vec![];
        let mut verified = 0usize;
        let mut actual_total = 0usize;
        for entry in &manifest.files {
            let (kind, id) = parse_vault_path(&entry.path)?;
            let full = in_dir.join(&entry.path);
            let meta = fs::metadata(&full).map_err(|_| {
                StoreError::Validation(format!("vault file missing: {}", entry.path))
            })?;
            if meta.len() as usize > VAULT_MAX_FILE_BYTES {
                return Err(StoreError::Validation(format!(
                    "vault file too large: {}",
                    entry.path
                )));
            }
            let bytes = fs::read(&full).map_err(|e| {
                StoreError::Validation(format!("vault file unreadable {}: {e}", entry.path))
            })?;
            actual_total = actual_total.saturating_add(bytes.len());
            if actual_total > VAULT_MAX_TOTAL_BYTES {
                return Err(StoreError::Validation(
                    "vault exceeds total size limit".into(),
                ));
            }
            if bytes.len() as u64 != entry.size {
                return Err(StoreError::Validation(format!(
                    "vault size mismatch for {}",
                    entry.path
                )));
            }
            if sha256_hex(&bytes) != entry.sha256.to_lowercase() {
                return Err(StoreError::Validation(format!(
                    "vault hash mismatch for {}",
                    entry.path
                )));
            }
            let text = String::from_utf8(bytes).map_err(|_| {
                StoreError::Validation(format!("vault file is not utf-8: {}", entry.path))
            })?;
            if let Some(pat) = scan_secrets(&text) {
                return Err(StoreError::Validation(format!(
                    "secret pattern detected in {}: {pat}",
                    entry.path
                )));
            }
            match kind {
                VaultKind::Route => {
                    let r = parse_route_markdown(&text).ok_or_else(|| {
                        StoreError::Validation(format!("invalid route markdown: {}", entry.path))
                    })?;
                    if r.id != id {
                        return Err(StoreError::Validation(format!(
                            "route id mismatch in {}",
                            entry.path
                        )));
                    }
                    routes.push(r);
                }
                VaultKind::Path => {
                    let p = parse_path_markdown(&text).ok_or_else(|| {
                        StoreError::Validation(format!("invalid path markdown: {}", entry.path))
                    })?;
                    if p.id != id {
                        return Err(StoreError::Validation(format!(
                            "path id mismatch in {}",
                            entry.path
                        )));
                    }
                    paths.push(p);
                }
            }
            verified += 1;
        }

        // Phase 2: merge (skip existing unless overwrite; never delete).
        let mut report = VaultImportReport {
            files_verified: verified,
            ..Default::default()
        };
        for r in routes {
            if self.get_route(&r.id)?.is_some() {
                if overwrite {
                    self.save_route(&r)?;
                    report.imported_routes += 1;
                } else {
                    report.skipped_routes += 1;
                }
            } else {
                self.save_route(&r)?;
                report.imported_routes += 1;
            }
        }
        let existing_paths: std::collections::HashSet<String> =
            self.list_paths()?.into_iter().map(|p| p.id).collect();
        for p in paths {
            if existing_paths.contains(&p.id) {
                if overwrite {
                    self.save_path(&p)?;
                    report.imported_paths += 1;
                } else {
                    report.skipped_paths += 1;
                }
            } else {
                self.save_path(&p)?;
                report.imported_paths += 1;
            }
        }
        Ok(report)
    }

    pub fn new_path_id() -> String {
        new_id("kp")
    }

    pub fn now_string() -> String {
        now()
    }
}
