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
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}
