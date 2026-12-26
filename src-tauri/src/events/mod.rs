//! Host → frontend event publishing.
//!
//! P1 defines the event names and payload contracts so later phases can emit
//! live monitoring events without changing the frontend subscription layer.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Name of the event emitted once startup completed.
pub const APP_READY_EVENT: &str = "app://ready";

/// Reserved event name for future background monitoring ticks.
/// Not emitted in P1.
#[allow(dead_code)]
pub const MONITORING_TICK_EVENT: &str = "monitoring://tick";

/// Payload of the `app://ready` event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppReadyPayload {
    pub data_mode: String,
    pub schema_version: i64,
}

/// Emits `app://ready`. Errors are logged instead of aborting startup because
/// a missing listener must not prevent the application from running.
pub fn emit_app_ready(app: &AppHandle, payload: AppReadyPayload) {
    if let Err(error) = app.emit(APP_READY_EVENT, payload) {
        eprintln!("[Aster] failed to emit {APP_READY_EVENT}: {error}");
    }
}
