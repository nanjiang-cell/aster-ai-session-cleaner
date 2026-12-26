//! Background monitoring: persisted settings, periodic rescan loop and the
//! `file_events` activity log.
//!
//! The monitoring thread is started once at app setup (`monitor::spawn`).
//! Every `refresh_interval_secs` seconds (when at least one monitoring switch
//! is on) it forces a real rescan of processes + session files, refreshes the
//! snapshot index and emits `monitoring://tick` so the UI can reload.

use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rusqlite::{params, Connection};
use tauri::{AppHandle, Emitter, Manager};

use crate::database::Database;
use crate::errors::AppError;
use crate::events::MONITORING_TICK_EVENT;
use crate::models::environment::{
    AppSettings, ArtifactInfo, FileEventInfo, MonitoringSettings, MonitoringTick,
};
use crate::services::scan::normalize_path;
use crate::services::AppState;
use crate::utils::time::now_iso8601;

/// `settings` table key under which [`AppSettings`] is stored as JSON.
const SETTINGS_KEY: &str = "app_settings";

/// Allowed refresh intervals (seconds) exposed in the UI.
pub const ALLOWED_INTERVALS: [u64; 4] = [15, 30, 60, 300];

/// De-duplicates `monitoring://tick` emission when several threads race.
static LAST_TICK_MS: AtomicI64 = AtomicI64::new(0);

/// Number of new `file_events` rows inserted by the latest compose/sync.
static LAST_SYNC_EVENTS: AtomicUsize = AtomicUsize::new(0);

/// Reads the persisted settings from an open connection (defaults when the
/// row does not exist yet or cannot be parsed).
pub fn read_settings(conn: &Connection) -> AppSettings {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            params![SETTINGS_KEY],
            |row| row.get(0),
        )
        .ok();
    raw.and_then(|text| serde_json::from_str::<AppSettings>(&text).ok())
        .unwrap_or_default()
}

fn save_settings(conn: &Connection, settings: &AppSettings) -> Result<(), AppError> {
    let json = serde_json::to_string(settings)
        .map_err(|error| AppError::Internal(format!("无法序列化设置：{error}")))?;
    conn.execute(
        "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        params![SETTINGS_KEY, json, now_iso8601()],
    )?;
    Ok(())
}

impl AppState {
    /// Current persisted application settings.
    pub fn settings(&self) -> Result<AppSettings, AppError> {
        self.database
            .with_connection(|conn| Ok(read_settings(conn)))
    }

    /// Validates + persists monitoring settings and returns the new settings.
    pub fn update_monitoring_settings(
        &self,
        next: &MonitoringSettings,
    ) -> Result<AppSettings, AppError> {
        if !ALLOWED_INTERVALS.contains(&next.refresh_interval_secs) {
            return Err(AppError::InvalidInput(format!(
                "不支持的刷新间隔：{} 秒（可选 {} 秒）",
                next.refresh_interval_secs,
                ALLOWED_INTERVALS
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(" / ")
            )));
        }
        let mut settings = self.settings()?;
        settings.monitoring = next.clone();
        self.database
            .with_connection(|conn| save_settings(conn, &settings))?;
        Ok(settings)
    }

    /// One monitoring tick: forced rescan (processes + session files + session
    /// artifacts), index refresh, file-event recording, and a summary for the
    /// frontend event payload.
    pub fn monitoring_tick(&self) -> Result<MonitoringTick, AppError> {
        let snapshot = self.snapshot(true)?;
        // `compose` synced artifacts + file_events; report how many new
        // activity rows that sync recorded.
        Ok(MonitoringTick {
            scanned_at: snapshot.scanned_at.clone(),
            sessions: snapshot.sessions.len(),
            artifacts: snapshot.artifacts.len(),
            instances: snapshot.agents.iter().map(|agent| agent.instances.len()).sum(),
            file_events_recorded: LAST_SYNC_EVENTS.load(Ordering::SeqCst),
        })
    }

    /// File activity records of one session (newest first).
    pub fn session_file_events(&self, session_id: &str) -> Result<Vec<FileEventInfo>, AppError> {
        self.database.with_connection(|conn| {
            let mut statement = conn.prepare(
                "SELECT id, session_id, agent_id, path, event_type, occurred_at, evidence_json
                 FROM file_events WHERE session_id = ?1
                 ORDER BY occurred_at DESC, id DESC LIMIT 60",
            )?;
            let rows = statement.query_map(params![session_id], |row| {
                let evidence_json: String = row.get(6)?;
                let mut evidence: Vec<String> = serde_json::from_str::<serde_json::Value>(&evidence_json)
                    .ok()
                    .and_then(|value| value.get("evidence").cloned())
                    .and_then(|value| serde_json::from_value::<Vec<String>>(value).ok())
                    .unwrap_or_default();
                if evidence.is_empty() {
                    if let Some(size) = serde_json::from_str::<serde_json::Value>(&evidence_json)
                        .ok()
                        .and_then(|value| value.get("sizeBytes").and_then(serde_json::Value::as_u64))
                    {
                        evidence.push(format!("文件大小：{size} 字节"));
                    }
                }
                Ok(FileEventInfo {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    agent_id: row.get(2)?,
                    path: row.get(3)?,
                    event_type: row.get(4)?,
                    occurred_at: row.get(5)?,
                    evidence,
                })
            })?;
            let mut events = Vec::new();
            for row in rows {
                events.push(row?);
            }
            Ok(events)
        })
    }
}

/// Records one file activity row (used for user file operations too).
pub(crate) fn record_file_event(
    conn: &Connection,
    session_id: Option<&str>,
    agent_id: Option<&str>,
    path: &str,
    event_type: &str,
    occurred_at: &str,
    evidence: &[String],
    size_bytes: Option<u64>,
) -> Result<(), AppError> {
    let evidence_json = serde_json::json!({
        "evidence": evidence,
        "sizeBytes": size_bytes,
    })
    .to_string();
    conn.execute(
        "INSERT INTO file_events (artifact_id, agent_id, session_id, process_instance_id, path, event_type, occurred_at, evidence_json)
         VALUES (
            (SELECT id FROM artifacts WHERE normalized_path = ?1),
            (SELECT id FROM agents WHERE id = ?2),
            (SELECT id FROM sessions WHERE id = ?3),
            NULL, ?4, ?5, ?6, ?7
         )",
        params![
            normalize_path(path),
            agent_id,
            session_id,
            path,
            event_type,
            occurred_at,
            evidence_json
        ],
    )?;
    Ok(())
}

/// Syncs the detected artifacts into the `artifacts` table and (when
/// `file_activity` monitoring is enabled) records `file_events` rows for them.
/// Returns the number of new file-event rows inserted.
pub(crate) fn sync_artifacts_and_events(
    conn: &mut Connection,
    artifacts: &[ArtifactInfo],
) -> Result<usize, AppError> {
    let file_activity = read_settings(conn).monitoring.file_activity;
    let mut recorded = 0usize;
    let tx = conn.transaction()?;
    for artifact in artifacts {
        let metadata = serde_json::json!({
            "kind": artifact.kind,
            "name": artifact.name,
            "evidence": artifact.evidence,
        })
        .to_string();
        tx.execute(
            "INSERT INTO artifacts (id, workspace_id, session_id, agent_id, path, normalized_path, size_bytes, created_at, modified_at, origin, confidence, metadata_json)
             VALUES (
                ?1,
                (SELECT id FROM workspaces WHERE id = ?2),
                (SELECT id FROM sessions WHERE id = ?3),
                (SELECT id FROM agents WHERE id = ?4),
                ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12
             )
             ON CONFLICT(normalized_path) DO UPDATE SET
                workspace_id = excluded.workspace_id,
                session_id = excluded.session_id,
                agent_id = excluded.agent_id,
                path = excluded.path,
                size_bytes = excluded.size_bytes,
                modified_at = excluded.modified_at,
                origin = excluded.origin,
                confidence = excluded.confidence,
                metadata_json = excluded.metadata_json",
            params![
                artifact.id,
                artifact.workspace_id,
                artifact.session_id,
                artifact.agent_id,
                artifact.path,
                normalize_path(&artifact.path),
                artifact.size_bytes as i64,
                artifact.created_at,
                artifact.modified_at,
                artifact_origin_str(artifact.origin),
                artifact.confidence,
                metadata,
            ],
        )?;

        if file_activity {
            let mut evidence = artifact.evidence.clone();
            evidence.push(format!("文件大小：{} 字节", artifact.size_bytes));
            let evidence_json = serde_json::json!({
                "evidence": evidence,
                "sizeBytes": artifact.size_bytes,
            })
            .to_string();
            let inserted = tx.execute(
                "INSERT INTO file_events (artifact_id, agent_id, session_id, process_instance_id, path, event_type, occurred_at, evidence_json)
                 SELECT
                    (SELECT id FROM artifacts WHERE normalized_path = ?1),
                    (SELECT id FROM agents WHERE id = ?2),
                    (SELECT id FROM sessions WHERE id = ?3),
                    NULL, ?4, 'modified', ?5, ?6
                 WHERE NOT EXISTS (
                    SELECT 1 FROM file_events WHERE path = ?4 AND event_type = 'modified' AND occurred_at = ?5
                 )",
                params![
                    normalize_path(&artifact.path),
                    artifact.agent_id,
                    artifact.session_id,
                    artifact.path,
                    artifact.modified_at,
                    evidence_json
                ],
            )?;
            recorded += inserted;
        }
    }
    tx.commit()?;
    LAST_SYNC_EVENTS.store(recorded, Ordering::SeqCst);
    Ok(recorded)
}

fn artifact_origin_str(origin: crate::models::domain::ArtifactOrigin) -> &'static str {
    use crate::models::domain::ArtifactOrigin::*;
    match origin {
        AiGenerated => "ai_generated",
        AiModified => "ai_modified",
        AiDeleted => "ai_deleted",
        Unknown => "unknown",
    }
}

/// Starts the background monitoring thread. Call once after `app.manage(state)`.
pub fn spawn(app: AppHandle) {
    std::thread::Builder::new()
        .name("aster-monitor".to_string())
        .spawn(move || {
            let mut last_run: Option<Instant> = None;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let state = app.state::<AppState>();
                let Ok(settings) = state.settings() else { continue };
                let monitoring = settings.monitoring;
                if !(monitoring.process_discovery || monitoring.session_index || monitoring.file_activity)
                {
                    last_run = None;
                    continue;
                }
                let interval = Duration::from_secs(monitoring.refresh_interval_secs.max(5));
                let due = last_run.map(|at| at.elapsed() >= interval).unwrap_or(true);
                if !due {
                    continue;
                }
                last_run = Some(Instant::now());
                match state.monitoring_tick() {
                    Ok(tick) => {
                        // Guard against two threads emitting the same tick.
                        let now_ms = chrono::Utc::now().timestamp_millis();
                        let previous = LAST_TICK_MS.swap(now_ms, Ordering::SeqCst);
                        if now_ms - previous > 500 {
                            if let Err(error) = app.emit(MONITORING_TICK_EVENT, &tick) {
                                eprintln!("[Aster] failed to emit {MONITORING_TICK_EVENT}: {error}");
                            }
                        }
                    }
                    Err(error) => {
                        eprintln!("[Aster] monitoring tick failed: {error}");
                    }
                }
            }
        })
        .expect("spawn aster-monitor thread");
}

/// Reads a stored setting from the database (used in tests).
#[allow(dead_code)]
pub fn read_settings_from(db: &Database) -> Result<AppSettings, AppError> {
    db.with_connection(|conn| Ok(read_settings(conn)))
}