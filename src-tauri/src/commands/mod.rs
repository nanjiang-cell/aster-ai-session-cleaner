//! Tauri command entry points.
//!
//! Naming convention: `snake_case` command names, grouped by domain prefix
//! (`get_*`, `list_*`, `backup_*`). Commands stay thin and delegate to
//! [`crate::services`] / [`crate::database`].

use tauri::State;

use crate::database;
use crate::errors::AppError;
use crate::models::app_info::{AppInfo, RuntimePathsInfo};
use crate::models::database::{BackupResult, DatabaseStatus, SchemaMigrationInfo};
use crate::models::environment::{
    AppSettings, AssignRequest, AttributionHistoryEntry, BackupFileInfo, DataDirectoryChange,
    EnvironmentSnapshot, FileEventInfo, LinkWorkspaceRequest, MonitoringSettings, RestoreResult,
};
use crate::services::{snapshot, AppState};

/// Scans the local environment (read-only) and returns the composed snapshot
/// (live scan + persisted overrides). `force` re-runs the scan.
#[tauri::command(async)]
pub fn scan_environment(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<EnvironmentSnapshot, AppError> {
    state.snapshot(force.unwrap_or(false))
}

/// Persists the favorite flag of a session and returns the refreshed snapshot.
#[tauri::command(async)]
pub fn session_set_favorite(
    state: State<'_, AppState>,
    session_id: String,
    favorite: bool,
) -> Result<EnvironmentSnapshot, AppError> {
    snapshot::set_favorite(&state.database, &session_id, favorite)?;
    state.snapshot(false)
}

/// Persists the tags of a session and returns the refreshed snapshot.
#[tauri::command(async)]
pub fn session_set_tags(
    state: State<'_, AppState>,
    session_id: String,
    tags: Vec<String>,
) -> Result<EnvironmentSnapshot, AppError> {
    snapshot::set_tags(&state.database, &session_id, tags)?;
    state.snapshot(false)
}

/// Manually attributes a session to an agent (persisted + history).
#[tauri::command(async)]
pub fn session_assign_to_agent(
    state: State<'_, AppState>,
    request: AssignRequest,
) -> Result<EnvironmentSnapshot, AppError> {
    snapshot::assign_to_agent(&state.database, &request)?;
    state.snapshot(false)
}

/// Manually links a session to a workspace (persisted + history).
#[tauri::command(async)]
pub fn session_link_workspace(
    state: State<'_, AppState>,
    request: LinkWorkspaceRequest,
) -> Result<EnvironmentSnapshot, AppError> {
    snapshot::link_workspace(&state.database, &request)?;
    state.snapshot(false)
}

/// Returns the attribution change history of a session.
#[tauri::command(async)]
pub fn session_attribution_history(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<AttributionHistoryEntry>, AppError> {
    snapshot::history(&state.database, &session_id)
}

/// Removes a session from Aster's own index (client files untouched).
#[tauri::command(async)]
pub fn session_forget(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.forget_session(&session_id)
}

/// Moves a session's source file(s) into Aster's quarantine folder
/// (recoverable — nothing is permanently deleted) and returns the new snapshot.
#[tauri::command(async)]
pub fn session_delete(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.delete_session(&session_id)
}

/// Permanently deletes a session's client-side source file(s) (irreversible).
#[tauri::command(async)]
pub fn session_purge(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.purge_session(&session_id)
}

/// Batch delete of an agent's content ("删除 Agent 内容" dialog).
#[tauri::command(async)]
pub fn agent_delete_content(
    state: State<'_, AppState>,
    agent_id: String,
    scope: String,
    session_mode: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.agent_delete_content(&agent_id, &scope, &session_mode)
}

/// Restores a quarantined record (moves files back to their original paths).
#[tauri::command(async)]
pub fn quarantine_restore(
    state: State<'_, AppState>,
    id: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.restore_quarantine(&id)
}

/// Permanently deletes a quarantined record's stored files.
#[tauri::command(async)]
pub fn quarantine_purge(
    state: State<'_, AppState>,
    id: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.purge_quarantine(&id)
}

/// File-level action for artifacts: `quarantine` or `purge` (protected/in-use checks).
#[tauri::command(async)]
pub fn file_action(
    state: State<'_, AppState>,
    path: String,
    mode: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.file_action(&path, &mode)
}

/// Unified session deletion: Aster index + client session data + session artifacts.
#[tauri::command(async)]
pub fn session_remove(
    state: State<'_, AppState>,
    session_id: String,
    session_mode: String,
    artifact_mode: String,
    artifact_ids: Vec<String>,
) -> Result<EnvironmentSnapshot, AppError> {
    state.remove_session(&session_id, &session_mode, &artifact_mode, &artifact_ids)
}

/// User-registered custom AI clients.
#[tauri::command(async)]
pub fn custom_agents_list(state: State<'_, AppState>) -> Result<Vec<crate::services::custom_agents::CustomAgentInfo>, AppError> {
    state.custom_agents()
}

#[tauri::command(async)]
pub fn custom_agent_add(
    state: State<'_, AppState>,
    input: crate::services::custom_agents::CustomAgentInput,
) -> Result<Vec<crate::services::custom_agents::CustomAgentInfo>, AppError> {
    state.add_custom_agent(&input)
}

#[tauri::command(async)]
pub fn custom_agent_remove(state: State<'_, AppState>, id: String) -> Result<Vec<crate::services::custom_agents::CustomAgentInfo>, AppError> {
    state.remove_custom_agent(&id)
}

/// Real preview of a deletion request (counts, sizes, exclusions, warnings).
#[tauri::command(async)]
pub fn deletion_preview(
    state: State<'_ , AppState>,
    request: crate::models::deletion::DeletionRequest,
) -> Result<crate::models::deletion::DeletionPreview, AppError> {
    state.deletion_preview(&request)
}

/// Executes a deletion request item by item and returns the recorded task.
#[tauri::command(async)]
pub fn deletion_execute(
    state: State<'_ , AppState>,
    request: crate::models::deletion::DeletionRequest,
) -> Result<crate::models::deletion::DeletionTask, AppError> {
    state.deletion_execute(&request)
}

/// Retries only the failed items of a task.
#[tauri::command(async)]
pub fn deletion_retry(
    state: State<'_ , AppState>,
    task_id: String,
) -> Result<crate::models::deletion::DeletionTask, AppError> {
    state.deletion_retry(&task_id)
}

/// Deletion history (latest tasks with items).
#[tauri::command(async)]
pub fn deletion_tasks(
    state: State<'_ , AppState>,
) -> Result<Vec<crate::models::deletion::DeletionTask>, AppError> {
    state.deletion_tasks()
}

/// Batch restore from quarantine (conflicts reported, never overwritten).
#[tauri::command(async)]
pub fn quarantine_restore_many(
    state: State<'_ , AppState>,
    ids: Vec<String>,
) -> Result<crate::models::deletion::RestoreManyResult, AppError> {
    state.quarantine_restore_many(&ids)
}

/// Opens a folder in the system file manager, or reveals a file in its folder.
/// Read-only: nothing is modified. The path must exist.
#[tauri::command(async)]
pub fn open_path(path: String) -> Result<(), AppError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("路径为空".to_string()));
    }
    let target = std::path::Path::new(trimmed);
    if !target.exists() {
        return Err(AppError::InvalidInput(format!("路径不存在：{trimmed}")));
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(std::iter::once(0)).collect()
        }

        // Launch explorer.exe explicitly with the folder / "/select,file"
        // argument. (Starting ShellExecute directly on a folder proved
        // unreliable on this machine — it can return SE_ERR_ACCESSDENIED.)
        let verb = wide("open");
        let exe = wide("explorer.exe");
        let params = if target.is_dir() {
            wide(&format!("\"{trimmed}\""))
        } else {
            wide(&format!("/select,\"{trimmed}\""))
        };
        let result: isize = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                exe.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize
        };
        // ShellExecuteW returns a value > 32 on success.
        if result > 32 {
            Ok(())
        } else {
            Err(AppError::Internal(format!(
                "无法打开路径（ShellExecute 返回 {result}）"
            )))
        }
    }
    #[cfg(not(windows))]
    {
        Err(AppError::NotImplemented("当前平台暂不支持打开文件夹".to_string()))
    }
}

/// Returns static application information and runtime mode.
#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, AppError> {
    Ok(AppInfo {
        name: "Aster".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        tauri_version: tauri::VERSION.to_string(),
        data_mode: state.paths.mode.as_str().to_string(),
        schema_version: state.database.current_version()?,
        live_monitoring_available: true,
    })
}

/// Returns the resolved runtime directories (read-only view for settings).
#[tauri::command]
pub fn get_runtime_paths(state: State<'_, AppState>) -> Result<RuntimePathsInfo, AppError> {
    Ok(state.paths.to_info())
}

/// Returns database status including migration counts and file size.
#[tauri::command]
pub fn get_database_status(state: State<'_, AppState>) -> Result<DatabaseStatus, AppError> {
    state.database.status()
}

/// Lists applied schema migrations in version order.
#[tauri::command]
pub fn list_schema_migrations(
    state: State<'_, AppState>,
) -> Result<Vec<SchemaMigrationInfo>, AppError> {
    state.database.list_migrations()
}

/// Creates a timestamped database backup inside the runtime `backups/`
/// directory. Never overwrites an existing backup file.
#[tauri::command]
pub fn backup_database(state: State<'_, AppState>) -> Result<BackupResult, AppError> {
    state.database.backup_to_dir(&state.paths.backups_dir)
}

/// Lists the database backups found in the runtime `backups/` directory,
/// newest first, with a read-only compatibility check for each file.
#[tauri::command(async)]
pub fn list_database_backups(state: State<'_, AppState>) -> Result<Vec<BackupFileInfo>, AppError> {
    database::list_backups(&state.paths.backups_dir)
}

/// Restores the live database from one of the backup files. A safety copy of
/// the current database is written to `backups/` first; the snapshot cache is
/// refreshed afterwards.
#[tauri::command(async)]
pub fn restore_database(
    state: State<'_, AppState>,
    path: String,
) -> Result<RestoreResult, AppError> {
    let target = std::path::PathBuf::from(path.trim());
    let result = state
        .database
        .restore_from_backup(&target, &state.paths.backups_dir)?;
    let _ = snapshot::ensure_default_rules(&state.database);
    state.invalidate_scan_cache();
    let _ = state.snapshot(false)?;
    Ok(result)
}

/// Persisted application settings (monitoring switches + refresh interval).
#[tauri::command(async)]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, AppError> {
    state.settings()
}

/// Validates and persists the monitoring settings.
#[tauri::command(async)]
pub fn update_monitoring_settings(
    state: State<'_, AppState>,
    settings: MonitoringSettings,
) -> Result<AppSettings, AppError> {
    state.update_monitoring_settings(&settings)
}

/// File activity records (`file_events`) of one session, newest first.
#[tauri::command(async)]
pub fn session_file_events(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<FileEventInfo>, AppError> {
    state.session_file_events(&session_id)
}

/// Adds a custom protection rule; effective for every later file operation.
#[tauri::command(async)]
pub fn protection_add_rule(
    state: State<'_, AppState>,
    name: String,
    rule_type: String,
    pattern: String,
    priority: Option<i64>,
    description: Option<String>,
) -> Result<EnvironmentSnapshot, AppError> {
    state.add_protection_rule(&name, &rule_type, &pattern, priority, description.as_deref())
}

/// Enables or disables a protection rule.
#[tauri::command(async)]
pub fn protection_set_rule_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<EnvironmentSnapshot, AppError> {
    state.set_protection_rule_enabled(&id, enabled)
}

/// Deletes a custom (or built-in) protection rule.
#[tauri::command(async)]
pub fn protection_delete_rule(
    state: State<'_, AppState>,
    id: String,
) -> Result<EnvironmentSnapshot, AppError> {
    state.delete_protection_rule(&id)
}

/// Sets the data directory for the next start; optionally migrates the
/// database, quarantine, config, history and backups to the new folder.
#[tauri::command(async)]
pub fn set_data_directory(
    state: State<'_, AppState>,
    new_dir: String,
    migrate: bool,
) -> Result<DataDirectoryChange, AppError> {
    state.set_data_directory(&new_dir, migrate)
}

/// Restarts the application (used after changing the data directory).
#[tauri::command]
pub fn restart_app(app: tauri::AppHandle) {
    app.restart();
}
