//! Aster (AI Session Cleaner) — Tauri application library.
//!
//! Module boundaries:
//! * [`commands`]  — thin Tauri command entry points (IPC surface)
//! * [`models`]    — data contracts shared with the frontend
//! * [`services`]  — business services and application state
//! * [`database`]  — SQLite connection, versioned migrations, status queries
//! * [`events`]    — host → frontend event publishing
//! * [`errors`]    — unified application error type
//! * [`utils`]     — small dependency-free helpers

pub mod commands;
pub mod database;
pub mod errors;
pub mod events;
pub mod models;
pub mod services;
pub mod utils;

use tauri::{Manager, WebviewWindowBuilder};

use crate::errors::AppError;
use crate::events::{emit_app_ready, AppReadyPayload};
use crate::services::AppState;

/// Builds and runs the Tauri application.
///
/// Startup sequence (P1):
/// 1. Resolve runtime paths (portable / development / executable-relative).
/// 2. Ensure the runtime data directories exist.
/// 3. Open the SQLite database and apply pending versioned migrations.
/// 4. Create the main window with a WebView2 data directory inside the
///    runtime data folder (never AppData).
/// 5. Register the shared [`AppState`] and emit `app://ready`.
///
/// If any step fails the error is reported instead of being silently ignored;
/// the database is never deleted or overwritten on failure.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let state = match AppState::initialize() {
                Ok(state) => state,
                Err(error) => {
                    eprintln!("[Aster] startup failed: {error}");
                    return Err(Box::new(error));
                }
            };

            // WebView2 stores localStorage / cache in a browser profile
            // directory. By default that is under %LOCALAPPDATA%, which breaks
            // portable mode and any restricted environment. Point it at the
            // runtime data folder instead.
            let webview_data_dir = state.paths.cache_dir.join("webview2");
            std::fs::create_dir_all(&webview_data_dir).map_err(|error| {
                Box::new(AppError::Path(format!(
                    "无法创建 WebView2 数据目录 {}：{error}",
                    webview_data_dir.display()
                ))) as Box<dyn std::error::Error>
            })?;

            // Windows are declared with `create: false` in tauri.conf.json so
            // they can be built here with the resolved data directory.
            let window_configs: Vec<_> = app.config().app.windows.clone();
            for window_config in &window_configs {
                if !window_config.create {
                    WebviewWindowBuilder::from_config(app.handle(), window_config)?
                        .data_directory(webview_data_dir.clone())
                        .build()?;
                }
            }

            let payload = AppReadyPayload {
                data_mode: state.paths.mode.as_str().to_string(),
                schema_version: state.database.current_version()?,
            };

            app.manage(state);
            crate::services::monitor::spawn(app.handle().clone());
            emit_app_ready(app.handle(), payload);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_runtime_paths,
            commands::get_database_status,
            commands::list_schema_migrations,
            commands::backup_database,
            commands::list_database_backups,
            commands::restore_database,
            commands::get_settings,
            commands::update_monitoring_settings,
            commands::session_file_events,
            commands::protection_add_rule,
            commands::protection_set_rule_enabled,
            commands::protection_delete_rule,
            commands::set_data_directory,
            commands::restart_app,
            commands::scan_environment,
            commands::session_set_favorite,
            commands::session_set_tags,
            commands::session_assign_to_agent,
            commands::session_link_workspace,
            commands::session_attribution_history,
            commands::session_forget,
            commands::session_delete,
            commands::session_purge,
            commands::session_remove,
            commands::agent_delete_content,
            commands::quarantine_restore,
            commands::quarantine_restore_many,
            commands::quarantine_purge,
            commands::deletion_preview,
            commands::deletion_execute,
            commands::deletion_retry,
            commands::deletion_tasks,
            commands::custom_agents_list,
            commands::custom_agent_add,
            commands::custom_agent_remove,
            commands::file_action,
            commands::open_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Aster");
}
