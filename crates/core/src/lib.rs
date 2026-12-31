pub mod compact;
pub mod embedding;
pub mod hash;
pub mod impact;
pub mod model;
pub mod recall;
pub mod store;

pub use compact::{CompactApply, CompactEstimate};
pub use model::{
    DailyImpact, EvalRun, EvalRunRecord, Event, EvolveReport, Graph, GraphEdge, GraphNode,
    ImpactReport, KnowledgePath, LifecycleChange, PruneReport, RecallHit, RecallLog, RecallResult,
    Route, RouteDraft, RouteStats, VaultFileEntry, VaultFilter, VaultImportReport, VaultManifest,
};
pub use recall::RecallQuery;
pub use store::{
    compute_confidence, Store, StoreError, VAULT_FORMAT, VAULT_MAX_FILES, VAULT_MAX_FILE_BYTES,
    VAULT_MAX_TOTAL_BYTES, VAULT_VERSION,
};
