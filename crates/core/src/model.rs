use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Route {
    pub id: String,
    pub problem_sig: String,
    pub task_type: String,
    pub stack: Vec<String>,
    pub tool_version: String,
    pub persona: Vec<String>,
    pub scope: String,
    pub source: String,
    pub status: String,
    pub verify_cmd: String,
    pub merged_from: Vec<String>,
    pub merged_into: Option<String>,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
    pub body: String,
    #[serde(default)]
    pub score: f64,
    #[serde(default = "default_confidence")]
    pub confidence: f64,
}

fn default_confidence() -> f64 {
    0.5
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RouteStats {
    pub ok: u32,
    pub fail: u32,
    pub last_success_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteDraft {
    pub problem_sig: String,
    #[serde(default)]
    pub task_type: String,
    #[serde(default)]
    pub stack: Vec<String>,
    #[serde(default)]
    pub tool_version: String,
    #[serde(default)]
    pub persona: Vec<String>,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub verify_cmd: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub route_id: String,
    pub kind: String,
    pub persona: Option<String>,
    pub evidence: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgePath {
    pub id: String,
    pub title: String,
    pub task_type: String,
    pub stack: Vec<String>,
    pub route_ids: Vec<String>,
    pub version: u32,
    pub created_at: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallHit {
    pub route: Route,
    pub similarity: f64,
    pub success_rate: f64,
    pub freshness: f64,
    pub score: f64,
    pub tokens: usize,
    pub matched: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallResult {
    pub query: String,
    pub budget_tokens: usize,
    pub tokens_used: usize,
    pub hits: Vec<RecallHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub status: String,
    pub score: f64,
    pub uses: u32,
    pub pinned: bool,
    #[serde(default)]
    pub ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallLog {
    pub id: i64,
    pub query: String,
    pub persona: Option<String>,
    pub tokens_used: usize,
    pub budget_tokens: usize,
    pub hits: usize,
    pub candidates: usize,
    pub baseline_tokens: usize,
    pub latency_us: i64,
    #[serde(default)]
    pub prefilter_candidates: Option<usize>,
    #[serde(default)]
    pub top_route: Option<String>,
    #[serde(default)]
    pub cache_hit: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyImpact {
    pub day: String,
    pub recalls: usize,
    pub tokens_used: usize,
    pub baseline_tokens: usize,
    pub tokens_saved: usize,
    pub avg_latency_ms: f64,
    pub p95_latency_ms: f64,
    pub avg_hits: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalRunRecord {
    pub cases: usize,
    pub passed: usize,
    pub pass_rate: f64,
    pub mean_precision_at_k: f64,
    pub mean_recall_at_k: f64,
    pub mrr: f64,
    pub pass_at_k: f64,
    pub pass_pow_k: f64,
    pub latency_p50_ms: f64,
    pub latency_p95_ms: f64,
    #[serde(default = "default_true")]
    pub gate_passed: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvalRun {
    pub id: i64,
    pub ran_at: String,
    pub cases: usize,
    pub passed: usize,
    pub pass_rate: f64,
    pub mean_precision_at_k: f64,
    pub mean_recall_at_k: f64,
    pub mrr: f64,
    pub pass_at_k: f64,
    pub pass_pow_k: f64,
    pub latency_p50_ms: f64,
    pub latency_p95_ms: f64,
    pub gate_passed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactReport {
    pub routes: usize,
    pub active_routes: usize,
    pub verified_routes: usize,
    pub paths: usize,
    pub library_tokens: usize,
    pub recalls: usize,
    pub hit_recalls: usize,
    pub tokens_used: usize,
    pub baseline_tokens: usize,
    pub tokens_saved: usize,
    pub savings_pct: f64,
    pub context_reduction_x: f64,
    pub avg_tokens_used: f64,
    pub avg_baseline_tokens: f64,
    pub avg_hits: f64,
    pub avg_latency_ms: f64,
    pub p50_latency_ms: f64,
    pub p95_latency_ms: f64,
    pub est_read_ms_saved: f64,
    pub est_read_ms_baseline: f64,
    pub est_read_ms_recall: f64,
    pub est_speedup_x: f64,
    pub assumed_tokens_per_sec: u32,
    pub daily: Vec<DailyImpact>,
    pub recent: Vec<RecallLog>,
    pub eval_history: Vec<EvalRun>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleChange {
    pub id: String,
    pub from: String,
    pub to: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneReport {
    pub threshold: f64,
    pub applied: bool,
    pub candidates: Vec<LifecycleChange>,
    pub kept: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvolveReport {
    pub checked: usize,
    pub transitions: Vec<LifecycleChange>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultFilter {
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultFileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultManifest {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub routes: usize,
    pub paths: usize,
    pub files: Vec<VaultFileEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultImportReport {
    pub imported_routes: usize,
    pub skipped_routes: usize,
    pub imported_paths: usize,
    pub skipped_paths: usize,
    pub files_verified: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}
