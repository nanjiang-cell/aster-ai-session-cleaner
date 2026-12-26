//! Application information and runtime path descriptors.

use serde::Serialize;

/// Static information about the running application and its runtime mode.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub tauri_version: String,
    /// `portable` | `development` | `executable` | `override`
    pub data_mode: String,
    pub schema_version: i64,
    /// Whether the live monitoring backend (background tick loop) is active.
    pub live_monitoring_available: bool,
}

/// Resolved runtime paths. Exposed read-only to the settings page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimePathsInfo {
    pub mode: String,
    pub executable_dir: String,
    pub data_dir: String,
    pub database_dir: String,
    pub database_file: String,
    pub config_dir: String,
    pub history_dir: String,
    pub cache_dir: String,
    pub logs_dir: String,
    pub quarantine_dir: String,
    pub backups_dir: String,
    pub portable_flag_present: bool,
}
