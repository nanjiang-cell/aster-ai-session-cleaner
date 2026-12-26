//! Real-environment snapshot contracts shared with the frontend.
//!
//! The scanner produces plain DTOs; the database only stores the live index
//! plus user overrides (favorite / tags / manual attribution). Everything the
//! UI shows is derived from the snapshot: there is no demo dataset.

use serde::{Deserialize, Serialize};

use crate::models::domain::{
    AgentActivityState, ArtifactOrigin, AttributionSource, SessionAttribution,
    SessionContentSupport, SessionRecognitionStatus, SessionSourceStatus, SessionStatus,
    WorkspaceLinkSource,
};

/// One running process instance of an agent product.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceInfo {
    pub instance_id: String,
    pub agent_id: String,
    pub pid: u32,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub is_foreground: bool,
    pub executable_path: Option<String>,
    pub window_title: Option<String>,
    pub state: AgentActivityState,
    pub state_reason: String,
    pub last_activity_at: Option<String>,
}

/// An agent product with aggregated state and counts.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub icon_key: String,
    pub adapter_id: Option<String>,
    pub executable_path: Option<String>,
    pub description: String,
    pub instances: Vec<InstanceInfo>,
    pub activity_state: AgentActivityState,
    pub state_reason: String,
    pub last_activity_at: Option<String>,
    pub session_count: usize,
    pub workspace_count: usize,
    pub artifact_count: usize,
    pub workspace_ids: Vec<String>,
}

/// A workspace derived from session working directories.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub path_accessible: bool,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub session_count: usize,
    pub artifact_count: usize,
    pub total_size_bytes: u64,
    pub agent_ids: Vec<String>,
}

/// A message preview extracted from the real session file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageInfo {
    pub id: String,
    pub sequence: i64,
    pub role: String,
    pub created_at: String,
    pub excerpt: String,
    pub token_count: Option<i64>,
}

/// A session (summary fields + message previews) discovered from a real client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub source_session_id: Option<String>,
    pub agent_id: Option<String>,
    pub instance_id: Option<String>,
    pub workspace_id: Option<String>,
    pub title: String,
    pub source_format: String,
    pub source_path: Option<String>,
    pub source_status: SessionSourceStatus,
    pub source_status_reason: String,
    pub content_support: SessionContentSupport,
    pub last_message_preview: Option<String>,
    pub started_at: String,
    pub last_activity_at: String,
    pub message_count: i64,
    pub token_count: Option<i64>,
    pub tags: Vec<String>,
    pub is_favorite: bool,
    pub status: SessionStatus,
    pub attribution: SessionAttribution,
    pub attribution_source: AttributionSource,
    pub attribution_confidence: f64,
    pub attribution_evidence: Vec<String>,
    pub workspace_source: WorkspaceLinkSource,
    pub recognition_status: SessionRecognitionStatus,
    pub recognition_reason: String,
    pub messages: Vec<MessageInfo>,
    /// Working directory discovered by the adapter; not serialized to the
    /// frontend, only used to build the workspace list during a scan.
    #[serde(skip)]
    pub workspace_cwd: Option<String>,
}

/// A verifiable relation between two entities (always carries evidence).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationInfo {
    pub id: String,
    pub source_type: String,
    pub source_id: String,
    pub source_label: String,
    pub target_type: String,
    pub target_id: String,
    pub target_label: String,
    pub relation_type: String,
    pub confidence: f64,
    pub evidence: Vec<String>,
    pub created_at: String,
}

/// A timeline activity entry derived from real sessions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityInfo {
    pub id: String,
    pub timestamp: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub description: String,
    pub agent_id: Option<String>,
    pub session_id: Option<String>,
    pub workspace_id: Option<String>,
    pub artifact_id: Option<String>,
}

/// Adapter detection result shown on the settings page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterDetection {
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: String,
    pub client_versions: Vec<String>,
    pub root_path: Option<String>,
    pub session_count: usize,
    pub detected: bool,
}

/// Built-in protection rule read from the database.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectionRuleInfo {
    pub id: String,
    pub name: String,
    pub rule_type: String,
    pub pattern: String,
    pub enabled: bool,
    pub priority: i64,
    pub description: String,
    pub created_at: String,
    pub updated_at: String,
}

/// A file that was moved into Aster's quarantine (e.g. a deleted session).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineItemInfo {
    pub id: String,
    pub original_path: String,
    pub quarantine_path: String,
    pub size_bytes: u64,
    pub reason: String,
    pub state: String,
    pub quarantined_at: String,
    pub restored_at: Option<String>,
}

/// An artifact placeholder for a future real artifact scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub workspace_id: Option<String>,
    pub session_id: Option<String>,
    pub agent_id: Option<String>,
    pub size_bytes: u64,
    pub created_at: String,
    pub modified_at: String,
    pub origin: ArtifactOrigin,
    pub confidence: f64,
    pub evidence: Vec<String>,
}

/// Complete snapshot of the local environment (real scan + user overrides).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentSnapshot {
    pub scanned_at: String,
    pub agents: Vec<AgentInfo>,
    pub workspaces: Vec<WorkspaceInfo>,
    pub sessions: Vec<SessionInfo>,
    pub artifacts: Vec<ArtifactInfo>,
    pub relations: Vec<RelationInfo>,
    pub activity: Vec<ActivityInfo>,
    pub adapters: Vec<AdapterDetection>,
    pub protection_rules: Vec<ProtectionRuleInfo>,
    /// Files currently in Aster's quarantine (moved here by "delete session").
    pub quarantine: Vec<QuarantineItemInfo>,
    /// Agent product logos extracted from the clients' own executables
    /// (`agent id -> data:image/x-icon;base64,...`).
    pub logos: std::collections::HashMap<String, String>,
}

/// Attribution change history entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttributionHistoryEntry {
    pub id: String,
    pub session_id: String,
    pub timestamp: String,
    pub actor: String,
    pub action: String,
    pub previous_agent_id: Option<String>,
    pub new_agent_id: Option<String>,
    pub previous_workspace_id: Option<String>,
    pub new_workspace_id: Option<String>,
    pub evidence: Vec<String>,
}

/// Manual attribution request.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignRequest {
    pub session_id: String,
    pub agent_id: String,
    pub workspace_id: Option<String>,
    pub evidence: String,
}

/// Manual workspace link request.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkWorkspaceRequest {
    pub session_id: String,
    pub workspace_id: String,
    pub evidence: String,
}

/// Background monitoring preferences (persisted in the `settings` table).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitoringSettings {
    /// Background ticks refresh the running Agent process list.
    pub process_discovery: bool,
    /// Background ticks refresh the local session index.
    pub session_index: bool,
    /// Record file activity of session-related files (`file_events`).
    pub file_activity: bool,
    /// Seconds between background monitoring ticks.
    pub refresh_interval_secs: u64,
}

impl Default for MonitoringSettings {
    fn default() -> Self {
        Self {
            process_discovery: true,
            session_index: true,
            file_activity: true,
            refresh_interval_secs: 30,
        }
    }
}

/// All persisted application settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub monitoring: MonitoringSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            monitoring: MonitoringSettings::default(),
        }
    }
}

/// One recorded file activity of a session-related file (`file_events`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEventInfo {
    pub id: i64,
    pub session_id: Option<String>,
    pub agent_id: Option<String>,
    pub path: String,
    /// `modified` | `quarantined` | `purged`
    pub event_type: String,
    pub occurred_at: String,
    pub evidence: Vec<String>,
}

/// Payload of the `monitoring://tick` event.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitoringTick {
    pub scanned_at: String,
    pub sessions: usize,
    pub artifacts: usize,
    pub instances: usize,
    pub file_events_recorded: usize,
}

/// A database backup file available for restore.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFileInfo {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub created_at: String,
    pub schema_version: i64,
    pub compatible: bool,
    pub note: String,
}

/// Result of restoring the database from a backup file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResult {
    pub restored_from: String,
    /// Automatic safety copy of the database taken right before restoring.
    pub safety_backup: Option<String>,
    pub schema_version: i64,
    pub migrations_applied: usize,
}

/// Result of changing the data directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataDirectoryChange {
    pub data_dir: String,
    pub location_file: String,
    pub migrated: bool,
}
