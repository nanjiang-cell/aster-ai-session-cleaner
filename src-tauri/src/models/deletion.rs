//! DTOs for the unified deletion engine (preview → execute → history → retry).

use serde::{Deserialize, Serialize};

/// One object the user asked to delete. `kind`: session | artifact | workspace | agent.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletionTarget {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub agent_id: Option<String>,
}

/// Unified delete request shared by single, batch and agent-level deletion.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeletionRequest {
    #[serde(default)]
    pub targets: Vec<DeletionTarget>,
    /// For session targets: also process artifacts whose attribution to the
    /// session is confirmed. Never inferred from names/timestamps.
    #[serde(default)]
    pub include_artifacts: bool,
    /// "quarantine" (recoverable) or "purge" (permanent).
    #[serde(default)]
    pub mode: String,
}

/// One line of the deletion preview / result (one per selected object).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletionItem {
    pub object_type: String,
    pub object_id: String,
    pub label: String,
    pub agent_id: Option<String>,
    pub agent_name: Option<String>,
    pub workspace_id: Option<String>,
    pub workspace_name: Option<String>,
    pub path: Option<String>,
    pub mode: String,
    /// pending | done | failed | excluded | cancelled
    pub state: String,
    pub error: Option<String>,
    pub size_bytes: i64,
    pub file_count: i64,
}

/// Computed plan for a request: real counts, exclusions with reasons.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletionPreview {
    pub mode: String,
    pub session_count: usize,
    pub artifact_count: usize,
    pub workspace_count: usize,
    pub file_count: usize,
    pub bytes: i64,
    pub ready_count: usize,
    pub excluded_count: usize,
    pub items: Vec<DeletionItem>,
    pub warnings: Vec<String>,
}

/// A persisted deletion task (shown in history).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletionTask {
    pub id: String,
    pub kind: String,
    pub mode: String,
    /// running | completed | partially_completed | failed
    pub status: String,
    pub created_at: String,
    pub finished_at: Option<String>,
    pub total: i64,
    pub completed: i64,
    pub failed: i64,
    pub excluded: i64,
    pub bytes: i64,
    pub message: Option<String>,
    pub items: Vec<DeletionItem>,
}

/// Outcome of a batch restore.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreManyResult {
    pub restored: Vec<String>,
    /// `(quarantine id, reason)` — original state untouched, retry after fixing.
    pub conflicts: Vec<RestoreConflict>,
    pub failed: Vec<RestoreConflict>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreConflict {
    pub id: String,
    pub reason: String,
}
