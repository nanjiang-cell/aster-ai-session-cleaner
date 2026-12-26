//! Application services.

pub mod custom_agents;
pub mod data_dir;
pub mod deletion;
pub mod monitor;
pub mod paths;
pub mod scan;
pub mod snapshot;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::params;

use crate::database::Database;
use crate::errors::AppError;
use crate::models::environment::{EnvironmentSnapshot, ProtectionRuleInfo};
use crate::services::paths::RuntimePaths;
use crate::services::scan::BaseScan;
use crate::utils::time::now_iso8601;

/// Shared application state managed by Tauri.
pub struct AppState {
    pub paths: RuntimePaths,
    pub database: Database,
    /// Cached raw scan (before overrides). `None` forces a rescan.
    scan: Mutex<Option<BaseScan>>,
    /// Session ids whose source file was moved to quarantine after the last
    /// scan (so the still-cached scan does not resurrect them).
    deleted_sessions: Mutex<Vec<String>>,
}

impl AppState {
    /// Initializes runtime paths, creates the data directories, opens the
    /// database, applies pending migrations and seeds built-in rules.
    pub fn initialize() -> Result<Self, AppError> {
        let paths = RuntimePaths::resolve_for_current_process()?;
        paths.ensure_directories()?;
        let database = Database::open(&paths.database_file)?;
        snapshot::ensure_default_rules(&database)?;
        // Recovery: tasks left in running/pending by an abnormal exit are
        // marked failed so they are visible in history and can be retried.
        let now = now_iso8601();
        let _ = database.with_connection(|conn| {
            conn.execute(
                "UPDATE deletion_tasks SET status = 'failed', message = '应用异常退出，任务中断；已完成项保持原状，可重试失败项', finished_at = ?1 WHERE status IN ('running', 'pending')",
                params![now],
            )?;
            conn.execute(
                "UPDATE deletion_task_items SET state = 'failed', error = '应用异常退出，操作中断', finished_at = ?2 WHERE state IN ('running', 'pending') AND task_id IN (SELECT id FROM deletion_tasks WHERE status = 'failed')",
                params![now, now],
            )?;
            Ok(())
        });
        Ok(Self {
            paths,
            database,
            scan: Mutex::new(None),
            deleted_sessions: Mutex::new(Vec::new()),
        })
    }

    /// Drops the "recently deleted sessions" filter so the next full rescan
    /// sees restored files again. Safe because a fresh scan reads the disk:
    /// sessions that are still in quarantine are simply absent there.
    pub(crate) fn clear_deleted_sessions(&self) {
        if let Ok(mut deleted) = self.deleted_sessions.lock() {
            deleted.clear();
        }
    }

    /// Forces the next snapshot to re-run the full scan (used after restoring
    /// a database backup or changing persisted index state).
    pub fn invalidate_scan_cache(&self) {
        self.clear_deleted_sessions();
        if let Ok(mut guard) = self.scan.lock() {
            *guard = None;
        }
    }

    /// Returns the composed environment snapshot (scan + overrides).
    /// `force` re-runs the scan; otherwise the cached scan is reused and only
    /// the overrides are re-read from the database.
    pub fn snapshot(&self, force: bool) -> Result<EnvironmentSnapshot, AppError> {
        let mut guard = self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
        if force || guard.is_none() {
            let mut fresh = scan::collect();
            // Registered custom AI clients: own icon + running state (merged in
            // `apply_custom_agents`) and read-only session files from their
            // registered data folders.
            if let Ok(custom) = self.custom_agents() {
                if !custom.is_empty() {
                    let mut extra = custom_agents::scan_custom_sessions(&custom);
                    fresh.sessions.append(&mut extra.sessions);
                    for seed in extra.workspaces {
                        if !fresh.workspaces.iter().any(|existing| existing.id == seed.id) {
                            fresh.workspaces.push(seed);
                        }
                    }
                    fresh
                        .sessions
                        .sort_by(|a, b| b.last_activity_at.cmp(&a.last_activity_at));
                }
            }
            if let Ok(deleted) = self.deleted_sessions.lock() {
                fresh.sessions.retain(|session| !deleted.contains(&session.id));
                fresh.artifacts.retain(|artifact| {
                    artifact
                        .session_id
                        .as_deref()
                        .map_or(true, |sid| !deleted.iter().any(|id| id == sid))
                });
            }
            *guard = Some(fresh);
        }
        let base = guard
            .as_ref()
            .ok_or_else(|| AppError::Internal("扫描缓存不可用".to_string()))?;
        let mut composed = snapshot::compose(&self.database, base)?;
        drop(guard);
        let _ = self.apply_custom_agents(&mut composed);
        Ok(composed)
    }

    /// Removes a session from Aster's own index only — the client's source
    /// files are left completely untouched. The session disappears from the
    /// snapshot immediately; a later explicit rescan will find it again.
    pub fn forget_session(&self, session_id: &str) -> Result<EnvironmentSnapshot, AppError> {
        let mut guard = self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
        let base = guard
            .as_mut()
            .ok_or_else(|| AppError::Internal("尚未完成初次扫描，请稍后重试".to_string()))?;
        if !base.sessions.iter().any(|item| item.id == session_id) {
            return Err(AppError::InvalidInput(format!("会话不存在：{session_id}")));
        }
        // Drop the index row (favorite / tags / attribution history of the
        // forgotten session go with it). Client files are not touched.
        self.database.with_connection(|conn| {
            conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
            Ok(())
        })?;
        base.sessions.retain(|item| item.id != session_id);
        base.artifacts
            .retain(|artifact| artifact.session_id.as_deref() != Some(session_id));
        snapshot::compose(&self.database, base)
    }

    /// "Deletes" a session by moving its source file(s) into Aster's own
    /// quarantine folder (recoverable — nothing is permanently deleted) and
    /// records the move in the `quarantine` table. Only files inside the
    /// supported client data folders are allowed.
    pub fn delete_session(&self, session_id: &str) -> Result<EnvironmentSnapshot, AppError> {
        let mut guard = self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
        let base = guard
            .as_mut()
            .ok_or_else(|| AppError::Internal("尚未完成初次扫描，请稍后重试".to_string()))?;
        self.delete_session_inner(base, session_id)?;
        snapshot::compose(&self.database, base)
    }

    /// Same as [`Self::delete_session`] but without composing the snapshot.
    /// Used by the batch deletion engine, which refreshes the snapshot once
    /// after all items finished.
    pub(crate) fn delete_session_quiet(&self, session_id: &str) -> Result<(), AppError> {
        let mut guard = self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
        let base = guard
            .as_mut()
            .ok_or_else(|| AppError::Internal("尚未完成初次扫描，请稍后重试".to_string()))?;
        self.delete_session_inner(base, session_id)
    }

    /// Moves one session's source file(s) to quarantine, records the move and
    /// drops the session from the cached base scan. The caller holds the scan
    /// lock and is responsible for composing a snapshot afterwards.
    fn delete_session_inner(&self, base: &mut BaseScan, session_id: &str) -> Result<(), AppError> {
        let session = base
            .sessions
            .iter()
            .find(|item| item.id == session_id)
            .ok_or_else(|| AppError::InvalidInput(format!("会话不存在：{session_id}")))?;
        let source_path = session
            .source_path
            .clone()
            .ok_or_else(|| AppError::InvalidInput("该会话没有可删除的来源文件".to_string()))?;
        let source_format = session.source_format.clone();
        let source_session_id = session.source_session_id.clone();
        let title = session.title.clone();

        let path = Path::new(&source_path);
        self.guard_client_path(path)?;
        let home = scan::home_dir().ok_or_else(|| AppError::Path("无法定位用户目录".to_string()))?;

        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let short: String = session_id
            .chars()
            .rev()
            .take(8)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let folder = self
            .paths
            .quarantine_dir
            .join("sessions")
            .join(format!("{stamp}-{short}"));
        std::fs::create_dir_all(&folder)?;

        let file_name = path
            .file_name()
            .map(|name| name.to_os_string())
            .unwrap_or_else(|| "session-file".into());
        let target = folder.join(&file_name);
        let agent_id = session.agent_id.clone();
        move_path(path, &target)?;
        let mut size = if target.is_dir() {
            dir_size(&target)
        } else {
            std::fs::metadata(&target).map(|meta| meta.len()).unwrap_or(0)
        };
        let mut originals = vec![source_path.clone()];

        // DeepSeek Harness keeps the raw session in a per-session directory;
        // move it too, otherwise the index cache would be rebuilt on next use.
        if source_format == "dsh-session-cache" {
            if let Some(uuid) = &source_session_id {
                let sessions_root = home.join(".dsh").join("sessions");
                if let Ok(buckets) = std::fs::read_dir(&sessions_root) {
                    for bucket in buckets.flatten() {
                        let candidate = bucket.path().join(format!("session-{uuid}"));
                        if candidate.is_dir() {
                            let dir_target = folder.join(format!("session-{uuid}"));
                            size += dir_size(&candidate);
                            move_path(&candidate, &dir_target)?;
                            originals.push(candidate.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }

        // 豆包 Agent 会话在 `workspace/conversation/<会话ID>/` 还留有后台任务产物，一并隔离。
        if let Some(conversation_dir) =
            doubao_conversation_dir(&source_format, source_session_id.as_deref(), &source_path)
        {
            self.guard_client_path(&conversation_dir)?;
            let dir_name = conversation_dir
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "conversation".to_string());
            let dir_target = folder.join(format!("conversation-{dir_name}"));
            size += dir_size(&conversation_dir);
            move_path(&conversation_dir, &dir_target)?;
            originals.push(conversation_dir.to_string_lossy().to_string());
        }

        let now = now_iso8601();
        let record_id = format!("q-{stamp}-{short}");
        let original = originals.join(" | ");
        let stored = folder.to_string_lossy().to_string();
        let reason = format!("用户删除会话：{title}");
        self.database.with_connection(|conn| {
            conn.execute(
                "INSERT INTO quarantine
                    (id, original_path, quarantine_path, size_bytes, sha256, reason, state, quarantined_at, restored_at, metadata_json)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5, 'quarantined', ?6, NULL, '{}')",
                params![record_id, original, stored, size as i64, reason, now],
            )?;
            let evidence = vec![format!("会话来源已移入隔离区：{source_path}")];
            let _ = monitor::record_file_event(
                conn,
                None,
                agent_id.as_deref(),
                &source_path,
                "quarantined",
                &now,
                &evidence,
                Some(size),
            );
            Ok(())
        })?;

        if let Ok(mut deleted) = self.deleted_sessions.lock() {
            if !deleted.contains(&session_id.to_string()) {
                deleted.push(session_id.to_string());
            }
        }
        // Update the cached scan in place instead of dropping it: dropping
        // forced a full rescan of all client data (~146 MB of JSON) after
        // every single deletion, which made deletes take 10+ seconds.
        base.sessions.retain(|item| item.id != session_id);
        base.artifacts
            .retain(|artifact| artifact.session_id.as_deref() != Some(session_id));
        Ok(())
    }

    /// Permanently deletes a session's client-side source file(s). Irreversible.
    /// Same path validation as `delete_session` (supported client folders only,
    /// not protected, not in use).
    pub fn purge_session(&self, session_id: &str) -> Result<EnvironmentSnapshot, AppError> {
        let mut guard = self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
        let base = guard
            .as_mut()
            .ok_or_else(|| AppError::Internal("尚未完成初次扫描，请稍后重试".to_string()))?;
        self.purge_session_inner(base, session_id)?;
        snapshot::compose(&self.database, base)
    }

    /// Same as [`Self::purge_session`] but without composing the snapshot.
    pub(crate) fn purge_session_quiet(&self, session_id: &str) -> Result<(), AppError> {
        let mut guard = self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
        let base = guard
            .as_mut()
            .ok_or_else(|| AppError::Internal("尚未完成初次扫描，请稍后重试".to_string()))?;
        self.purge_session_inner(base, session_id)
    }

    fn purge_session_inner(&self, base: &mut BaseScan, session_id: &str) -> Result<(), AppError> {
        let session = base
            .sessions
            .iter()
            .find(|item| item.id == session_id)
            .cloned()
            .ok_or_else(|| AppError::InvalidInput(format!("会话不存在：{session_id}")))?;
        let source_path = session
            .source_path
            .clone()
            .ok_or_else(|| AppError::InvalidInput("该会话没有可删除的来源文件".to_string()))?;
        let path = Path::new(&source_path);
        self.guard_client_path(path)?;
        if path.is_file() && is_file_in_use(path) {
            return Err(AppError::InvalidInput(format!("文件正在被占用，无法删除：{source_path}")));
        }
        let home = scan::home_dir().ok_or_else(|| AppError::Path("无法定位用户目录".to_string()))?;
        if session.source_format == "dsh-session-cache" {
            if let Some(uuid) = &session.source_session_id {
                if let Ok(buckets) = std::fs::read_dir(home.join(".dsh").join("sessions")) {
                    for bucket in buckets.flatten() {
                        let candidate = bucket.path().join(format!("session-{uuid}"));
                        if candidate.is_dir() {
                            std::fs::remove_dir_all(&candidate)?;
                        }
                    }
                }
            }
        }
        if let Some(conversation_dir) =
            doubao_conversation_dir(&session.source_format, session.source_session_id.as_deref(), &source_path)
        {
            self.guard_client_path(&conversation_dir)?;
            std::fs::remove_dir_all(&conversation_dir)?;
        }
        if path.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
        self.database.with_connection(|conn| {
            conn.execute("DELETE FROM sessions WHERE id = ?1", params![session_id])?;
            let evidence = vec![format!("用户在 Aster 中永久删除了该会话的来源：{source_path}")];
            let _ = monitor::record_file_event(
                conn,
                None,
                session.agent_id.as_deref(),
                &source_path,
                "purged",
                &now_iso8601(),
                &evidence,
                None,
            );
            Ok(())
        })?;
        base.sessions.retain(|item| item.id != session_id);
        base.artifacts
            .retain(|artifact| artifact.session_id.as_deref() != Some(session_id));
        Ok(())
    }

    /// purge to every session of the agent. `files` deletes the artifacts
    /// attributed to the agent (quarantine / purge); `both` removes sessions
    /// and those artifacts in one go.
    pub fn agent_delete_content(
        &self,
        agent_id: &str,
        scope: &str,
        session_mode: &str,
    ) -> Result<EnvironmentSnapshot, AppError> {
        if !matches!(scope, "sessions" | "files" | "both") {
            return Err(AppError::InvalidInput("未知的删除范围".to_string()));
        }
        if !matches!(session_mode, "index" | "quarantine" | "purge") {
            return Err(AppError::InvalidInput("未知的处理方式".to_string()));
        }
        let (ids, artifact_paths): (Vec<String>, Vec<String>) = {
            let guard = self
                .scan
                .lock()
                .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
            let base = guard
                .as_ref()
                .ok_or_else(|| AppError::Internal("尚未完成初次扫描，请稍后重试".to_string()))?;
            let known = base
                .sessions
                .iter()
                .any(|item| item.agent_id.as_deref() == Some(agent_id))
                || base.instances.iter().any(|item| item.agent_id == agent_id)
                || base.installed.iter().any(|id| id == agent_id);
            if !known {
                return Err(AppError::InvalidInput(format!("Agent 不存在：{agent_id}")));
            }
            let session_ids = base
                .sessions
                .iter()
                .filter(|item| item.agent_id.as_deref() == Some(agent_id))
                .map(|item| item.id.clone())
                .collect();
            let paths = base
                .artifacts
                .iter()
                .filter(|artifact| artifact.agent_id.as_deref() == Some(agent_id))
                .map(|artifact| artifact.path.clone())
                .collect();
            (session_ids, paths)
        };

        let mut failures: Vec<String> = Vec::new();
        if matches!(scope, "files" | "both") && session_mode != "index" {
            for artifact_path in artifact_paths {
                if let Err(error) = self.file_action_core(&artifact_path, session_mode) {
                    failures.push(format!("{artifact_path}: {error}"));
                }
            }
            if !failures.is_empty() && scope == "files" {
                return Err(AppError::Internal(format!(
                    "部分文件处理失败（其余已完成）：{}",
                    failures.join("；")
                )));
            }
        }
        if matches!(scope, "sessions" | "both") {
            for id in ids {
                let result = match session_mode {
                    "index" => self.forget_session(&id),
                    "quarantine" => self.delete_session(&id),
                    _ => self.purge_session(&id),
                };
                if let Err(error) = result {
                    failures.push(format!("{id}: {error}"));
                }
            }
        }
        if !failures.is_empty() {
            return Err(AppError::Internal(format!(
                "部分会话处理失败（其余已完成）：{}",
                failures.join("；")
            )));
        }
        self.snapshot(false)
    }

    /// Restores a quarantined record: moves the stored file(s) back to the
    /// original location(s) and marks the record as restored.
    pub fn restore_quarantine(&self, id: &str) -> Result<EnvironmentSnapshot, AppError> {
        let (original, stored, state): (String, String, String) =
            self.database.with_connection(|conn| {
                conn.query_row(
                    "SELECT original_path, quarantine_path, state FROM quarantine WHERE id = ?1",
                    params![id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(|_| AppError::InvalidInput(format!("隔离记录不存在：{id}")))
            })?;
        if state != "quarantined" {
            return Err(AppError::InvalidInput("该记录不是已隔离状态".to_string()));
        }
        let folder = Path::new(&stored);
        for item in original.split(" | ") {
            let Some(name) = Path::new(item).file_name() else {
                continue;
            };
            let source = folder.join(name);
            if !source.exists() {
                continue;
            }
            if let Some(parent) = Path::new(item).parent() {
                std::fs::create_dir_all(parent)?;
            }
            move_path(&source, Path::new(item))?;
        }
        let now = now_iso8601();
        self.database.with_connection(|conn| {
            conn.execute(
                "UPDATE quarantine SET state = 'restored', restored_at = ?2 WHERE id = ?1",
                params![id, now],
            )?;
            Ok(())
        })?;
        // A restored session must become visible again on the forced rescan.
        self.clear_deleted_sessions();
        *self
            .scan
            .lock()
            .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))? = None;
        self.snapshot(false)
    }

    /// Permanently deletes a quarantined record's stored files.
    pub fn purge_quarantine(&self, id: &str) -> Result<EnvironmentSnapshot, AppError> {
        let (stored, state): (String, String) = self.database.with_connection(|conn| {
            conn.query_row(
                "SELECT quarantine_path, state FROM quarantine WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|_| AppError::InvalidInput(format!("隔离记录不存在：{id}")))
        })?;
        if state != "quarantined" {
            return Err(AppError::InvalidInput("该记录不是已隔离状态".to_string()));
        }
        let folder = Path::new(&stored);
        if folder.is_dir() {
            std::fs::remove_dir_all(folder)?;
        } else if folder.exists() {
            std::fs::remove_file(folder)?;
        }
        self.database.with_connection(|conn| {
            conn.execute("UPDATE quarantine SET state = 'purged' WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        self.snapshot(false)
    }

    /// File-level action for artifacts: `quarantine` moves the file into Aster's
    /// quarantine, `purge` permanently deletes it. Protection rules and
    /// in-use checks always apply; the original stays intact on any failure.
    pub fn file_action(&self, path: &str, mode: &str) -> Result<EnvironmentSnapshot, AppError> {
        self.file_action_core(path, mode)?;
        self.snapshot(false)
    }

    /// Core of [`Self::file_action`] without the trailing snapshot compose.
    /// Callers that run several file actions in a row compose once at the end.
    pub(crate) fn file_action_core(&self, path: &str, mode: &str) -> Result<(), AppError> {
        let target = Path::new(path);
        if !target.exists() {
            return Err(AppError::InvalidInput(format!("文件不存在：{path}")));
        }
        if let Some(reason) = self.protection_violation(target) {
            return Err(AppError::InvalidInput(format!("受保护，无法操作：{reason}")));
        }
        if is_file_in_use(target) {
            return Err(AppError::InvalidInput(format!("文件正在被使用，无法操作：{path}")));
        }
        let size_before = std::fs::metadata(target).map(|meta| meta.len()).unwrap_or(0);
        match mode {
            "quarantine" => {
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                let name = target
                    .file_name()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_else(|| "file".to_string());
                let folder = self.paths.quarantine_dir.join("files").join(format!("{stamp}-{name}"));
                std::fs::create_dir_all(&folder)?;
                let stored = folder.join(&name);
                move_path(target, &stored)?;
                let now = now_iso8601();
                let record_id = format!("qf-{stamp}-{}", &crate::utils::checksum::fnv1a64_hex(path.as_bytes())[..8]);
                let reason = format!("用户移入隔离区：{name}");
                let size = std::fs::metadata(&stored).map(|meta| meta.len()).unwrap_or(0) as i64;
                self.database.with_connection(|conn| {
                    conn.execute(
                        "INSERT INTO quarantine
                            (id, original_path, quarantine_path, size_bytes, sha256, reason, state, quarantined_at, restored_at, metadata_json)
                         VALUES (?1, ?2, ?3, ?4, NULL, ?5, 'quarantined', ?6, NULL, '{}')",
                        params![record_id, path, folder.to_string_lossy().to_string(), size, reason, now],
                    )?;
                    Ok(())
                })?;
            }
            "purge" => {
                if target.is_dir() {
                    std::fs::remove_dir_all(target)?;
                } else {
                    std::fs::remove_file(target)?;
                }
            }
            _ => return Err(AppError::InvalidInput("未知的文件处理方式".to_string())),
        }
        // The artifact no longer exists at its original path → drop it from
        // the cached scan so composed snapshots stop listing it.
        let key = scan::normalize_path(path);
        if let Ok(mut guard) = self.scan.lock() {
            if let Some(base) = guard.as_mut() {
                base.artifacts
                    .retain(|artifact| scan::normalize_path(&artifact.path) != key);
            }
        }
        // Record the operation in the file activity log.
        let (event_type, description) = if mode == "quarantine" {
            ("quarantined", "用户在 Aster 中将该文件移入隔离区")
        } else {
            ("purged", "用户在 Aster 中永久删除了该文件")
        };
        let evidence = vec![description.to_string()];
        let _ = self.database.with_connection(|conn| {
            monitor::record_file_event(
                conn,
                None,
                None,
                path,
                event_type,
                &now_iso8601(),
                &evidence,
                Some(size_before),
            )
        });
        Ok(())
    }

    /// Session deletion with independent handling of:
    ///   A) Aster index record (always part of the session action),
    ///   B) client session data (`session_mode`: index=keep / quarantine / purge),
    ///   C) session artifacts (`artifact_mode`: keep / quarantine / purge).
    /// Only artifacts explicitly attributed to this session are considered;
    /// unconfirmed / protected / in-use artifacts block the artifact action.
    pub fn remove_session(
        &self,
        session_id: &str,
        session_mode: &str,
        artifact_mode: &str,
        artifact_ids: &[String],
    ) -> Result<EnvironmentSnapshot, AppError> {
        if !matches!(session_mode, "index" | "quarantine" | "purge") {
            return Err(AppError::InvalidInput("未知的会话处理方式".to_string()));
        }
        if !matches!(artifact_mode, "keep" | "quarantine" | "purge") {
            return Err(AppError::InvalidInput("未知的会话产物处理方式".to_string()));
        }
        let snapshot = self.snapshot(false)?;
        // Only artifacts of THIS session that the user explicitly checked
        // (artifact_ids) are processed; unchecked ones are kept untouched.
        let artifacts: Vec<_> = snapshot
            .artifacts
            .iter()
            .filter(|artifact| {
                artifact.session_id.as_deref() == Some(session_id)
                    && artifact_ids.iter().any(|id| id == &artifact.id)
            })
            .cloned()
            .collect();
        let mut artifact_failures: Vec<String> = Vec::new();
        if artifact_mode != "keep" {
            for artifact in &artifacts {
                // The user explicitly checked this artifact → proceed. Path
                // protection rules and in-use checks are still enforced by
                // `file_action`. A vanished / already-deleted artifact is not
                // an error and must never produce a red failure toast.
                if !Path::new(&artifact.path).exists() {
                    continue;
                }
                if let Err(error) = self.file_action_core(&artifact.path, artifact_mode) {
                    artifact_failures.push(format!("{}：{error}", artifact.name));
                }
            }
        }
        // The session action already returns a freshly composed snapshot;
        // compose no extra time here. If the client source file is already
        // missing, downgrade to an index-only removal so the user is never
        // stuck with an undeletable session.
        let source_missing = snapshot
            .sessions
            .iter()
            .find(|item| item.id == session_id)
            .and_then(|item| item.source_path.as_deref())
            .map(|path| !Path::new(path).exists())
            .unwrap_or(false);
        let effective_mode = if source_missing { "index" } else { session_mode };
        let updated = match effective_mode {
            "index" => self.forget_session(session_id)?,
            "quarantine" => self.delete_session(session_id)?,
            _ => self.purge_session(session_id)?,
        };
        if !artifact_failures.is_empty() {
            return Err(AppError::Internal(format!(
                "会话已删除，但以下产物处理失败（原文件已保留）：{}",
                artifact_failures.join("；")
            )));
        }
        Ok(updated)
    }
}

impl AppState {
    /// Only paths inside the supported client data folders (built-in clients
    /// + registered custom agents' data directories) may be touched by
    /// session file operations.
    pub(crate) fn guard_client_path(&self, path: &Path) -> Result<(), AppError> {
        let canonical = path
            .canonicalize()
            .map_err(|_| AppError::InvalidInput(format!("文件不存在：{}", path.display())))?;
        let home = scan::home_dir().ok_or_else(|| AppError::Path("无法定位用户目录".to_string()))?;
        let mut roots: Vec<PathBuf> = vec![
            home.join(".codex"),
            home.join(".workbuddy"),
            home.join(".dsh"),
            home.join(".claude"),
            home.join("Doubao").join("chats"),
        ];
        if let Some(root) = scan::doubao::agent_sessions_root() {
            roots.push(root);
        }
        if let Some(root) = scan::doubao::agent_conversation_root() {
            roots.push(root);
        }
        if let Ok(custom) = self.custom_agents() {
            for entry in custom {
                if let Some(dir) = entry.data_dir {
                    roots.push(PathBuf::from(dir));
                }
            }
        }
        let allowed = roots.iter().any(|root| match root.canonicalize() {
            Ok(root) => canonical.starts_with(&root),
            Err(_) => false,
        });
        if !allowed {
            return Err(AppError::InvalidInput(format!(
                "拒绝操作：{} 不在受支持的客户端数据目录内",
                path.display()
            )));
        }
        if let Some(reason) = self.protection_violation(&canonical) {
            return Err(AppError::InvalidInput(format!("受保护，无法操作：{reason}")));
        }
        Ok(())
    }

    /// Protection rules stored in the database, ordered by priority.
    pub fn protection_rules(&self) -> Result<Vec<ProtectionRuleInfo>, AppError> {
        self.database
            .with_connection(|conn| snapshot::load_rules(conn))
    }

    /// Evaluates the enabled protection rules against `path`. Rules are read
    /// from the database on every check, so edits in the UI apply immediately
    /// to every destructive operation.
    pub(crate) fn protection_violation(&self, path: &Path) -> Option<String> {
        let rules = self.protection_rules().unwrap_or_default();
        protection_violation_with_rules(&rules, path)
    }

    /// Adds a custom protection rule. Returns the refreshed snapshot.
    pub fn add_protection_rule(
        &self,
        name: &str,
        rule_type: &str,
        pattern: &str,
        priority: Option<i64>,
        description: Option<&str>,
    ) -> Result<EnvironmentSnapshot, AppError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::InvalidInput("请填写规则名称".to_string()));
        }
        if name.chars().count() > 40 {
            return Err(AppError::InvalidInput("规则名称不能超过 40 个字符".to_string()));
        }
        if !matches!(rule_type, "path_prefix" | "extension" | "glob" | "workspace") {
            return Err(AppError::InvalidInput("未知的规则类型".to_string()));
        }
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return Err(AppError::InvalidInput("请填写匹配内容（路径、扩展名或通配符）".to_string()));
        }
        if pattern.chars().count() > 260 {
            return Err(AppError::InvalidInput("匹配内容不能超过 260 个字符".to_string()));
        }
        match rule_type {
            "extension" => {
                if pattern.contains('\\') || pattern.contains('/') {
                    return Err(AppError::InvalidInput("扩展名规则只填写扩展名，例如 .log（不要包含路径）".to_string()));
                }
            }
            "path_prefix" | "workspace" => {
                let expanded = expand_pattern(pattern);
                let looks_absolute = expanded.len() >= 3
                    && (expanded.as_bytes()[1] == b':'
                        || expanded.starts_with("\\\\")
                        || expanded.starts_with('/'));
                if !looks_absolute {
                    return Err(AppError::InvalidInput(
                        "路径规则需要填写绝对路径（例如 D:\\archive 或 %USERPROFILE%\\Documents）".to_string(),
                    ));
                }
            }
            _ => {}
        }
        let priority = priority.unwrap_or(100).clamp(1, 999);
        let description = description.map(str::trim).filter(|value| !value.is_empty());
        let id = format!("rule-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let now = now_iso8601();
        self.database.with_connection(|conn| {
            conn.execute(
                "INSERT INTO protection_rules (id, name, rule_type, pattern, enabled, priority, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?7)",
                params![id, name, rule_type, pattern, priority, description, now],
            )?;
            Ok(())
        })?;
        self.snapshot(false)
    }

    /// Enables or disables one protection rule. Returns the refreshed snapshot.
    pub fn set_protection_rule_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<EnvironmentSnapshot, AppError> {
        let changed = self.database.with_connection(|conn| {
            let count = conn.execute(
                "UPDATE protection_rules SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, if enabled { 1 } else { 0 }, now_iso8601()],
            )?;
            Ok(count)
        })?;
        if changed == 0 {
            return Err(AppError::InvalidInput(format!("保护规则不存在：{id}")));
        }
        self.snapshot(false)
    }

    /// Deletes a protection rule. Returns the refreshed snapshot.
    pub fn delete_protection_rule(&self, id: &str) -> Result<EnvironmentSnapshot, AppError> {
        let changed = self.database.with_connection(|conn| {
            let count = conn.execute("DELETE FROM protection_rules WHERE id = ?1", params![id])?;
            Ok(count)
        })?;
        if changed == 0 {
            return Err(AppError::InvalidInput(format!("保护规则不存在：{id}")));
        }
        self.snapshot(false)
    }
}

/// Expands `%VAR%` environment tokens and a leading `~` in a rule pattern.
/// 豆包 Agent 会话在 `workspace/conversation/<会话ID>/` 下还留有后台任务产物；
/// 只对 `doubao-agent-session` 生效，且路径必须严格落在 `conversation` 目录内。
fn doubao_conversation_dir(
    source_format: &str,
    source_session_id: Option<&str>,
    source_path: &str,
) -> Option<PathBuf> {
    if source_format != "doubao-agent-session" {
        return None;
    }
    let id = source_session_id?.trim();
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\']) {
        return None;
    }
    let workspace = Path::new(source_path).parent()?.parent()?;
    let candidate = workspace.join("conversation").join(id);
    (candidate.is_dir() && candidate != Path::new(source_path)).then_some(candidate)
}

fn expand_pattern(pattern: &str) -> String {
    let mut out = pattern.trim().to_string();
    for var in ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "WINDIR"] {
        let token = format!("%{var}%");
        let lower = out.to_lowercase();
        if let Some(index) = lower.find(&token.to_lowercase()) {
            if let Ok(value) = std::env::var(var) {
                out.replace_range(index..index + token.len(), &value);
            }
        }
    }
    if out == "~" || out.starts_with("~\\") || out.starts_with("~/") {
        if let Some(home) = scan::home_dir() {
            out = format!("{}{}", home.to_string_lossy(), &out[1..]);
        }
    }
    out
}

/// Lower-cases a path, normalizes separators and strips the Windows
/// extended-length prefix + trailing separators (drive roots become `c:`).
fn normalize_for_match(path: &str) -> String {
    let raw = path.trim().to_lowercase().replace('/', "\\");
    let stripped = raw.strip_prefix("\\\\?\\").unwrap_or(&raw).to_string();
    stripped.trim_end_matches('\\').to_string()
}

fn is_drive_root(normalized: &str) -> bool {
    let bytes = normalized.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Evaluates protection rules against one path. Disabled rules are skipped;
/// rules run in priority order and the first hit wins.
pub(crate) fn protection_violation_with_rules(
    rules: &[ProtectionRuleInfo],
    path: &Path,
) -> Option<String> {
    let raw = path.to_string_lossy().to_lowercase();
    let stripped = raw.strip_prefix("\\\\?\\").unwrap_or(&raw);
    let normalized = normalize_for_match(stripped);
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let mut ordered: Vec<&ProtectionRuleInfo> = rules.iter().filter(|rule| rule.enabled).collect();
    ordered.sort_by_key(|rule| rule.priority);

    for rule in ordered {
        let hit = match rule.rule_type.as_str() {
            // `path_prefix` and `workspace` both protect a directory subtree.
            "path_prefix" | "workspace" => {
                let expanded = normalize_for_match(&expand_pattern(&rule.pattern));
                if is_drive_root(&expanded) {
                    // A drive-root rule protects only files placed directly in
                    // that root (e.g. C:\pagefile.sys), never whole drives.
                    let root_with_sep = format!("{expanded}\\");
                    normalized.starts_with(&root_with_sep)
                        && !normalized[root_with_sep.len()..].contains('\\')
                } else if expanded.is_empty() {
                    false
                } else {
                    normalized == expanded || normalized.starts_with(&format!("{expanded}\\"))
                }
            }
            "extension" => {
                let pattern = rule.pattern.trim().to_lowercase();
                let pattern = if pattern.starts_with('.') {
                    pattern
                } else {
                    format!(".{pattern}")
                };
                if pattern.contains('*') || pattern.contains('?') {
                    glob_match(&pattern, &file_name)
                } else {
                    !file_name.is_empty() && file_name.ends_with(&pattern)
                }
            }
            "glob" => {
                let pattern = rule.pattern.trim().replace('\\', "/").to_lowercase();
                if pattern.contains('/') {
                    glob_match(&pattern, &normalized.replace('\\', "/"))
                } else {
                    glob_match(&pattern, &file_name)
                }
            }
            _ => false,
        };
        if hit {
            return Some(format!("命中保护规则「{}」", rule.name));
        }
    }
    None
}

/// Glob matcher: `**` crosses `/`, `*` and `?` do not.
fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    glob_rec(&pattern, &text)
}

fn glob_rec(pattern: &[char], text: &[char]) -> bool {
    if pattern.is_empty() {
        return text.is_empty();
    }
    if pattern.len() >= 2 && pattern[0] == '*' && pattern[1] == '*' {
        let mut rest = &pattern[2..];
        while rest.first() == Some(&'*') {
            rest = &rest[1..];
        }
        // `**/` may also match zero directories.
        if rest.first() == Some(&'/') && glob_rec(&rest[1..], text) {
            return true;
        }
        for index in 0..=text.len() {
            if glob_rec(rest, &text[index..]) {
                return true;
            }
        }
        return false;
    }
    match pattern[0] {
        '*' => {
            for index in 0..=text.len() {
                if glob_rec(&pattern[1..], &text[index..]) {
                    return true;
                }
                if index < text.len() && text[index] == '/' {
                    break;
                }
            }
            false
        }
        '?' => !text.is_empty() && text[0] != '/' && glob_rec(&pattern[1..], &text[1..]),
        expected => {
            !text.is_empty() && text[0] == expected && glob_rec(&pattern[1..], &text[1..])
        }
    }
}

/// Best-effort "is this file held open by another process" check.
/// Only a real sharing / lock violation counts as "in use" — a read-only
/// attribute or an access-denied (e.g. sandbox) is NOT reported as "in use".
fn is_file_in_use(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    match std::fs::OpenOptions::new().write(true).open(path) {
        Ok(_) => false,
        Err(error) => matches!(error.raw_os_error(), Some(32) | Some(33)),
    }
}

/// Clears the read-only attribute so a file can be moved/deleted.
fn clear_readonly(path: &Path) {
    if let Ok(metadata) = std::fs::metadata(path) {
        let mut permissions = metadata.permissions();
        if permissions.readonly() {
            permissions.set_readonly(false);
            let _ = std::fs::set_permissions(path, permissions);
        }
    }
}

/// Moves a file or directory (rename first, copy+remove as a fallback across
/// volumes). Never destroys the source unless the copy succeeded.
fn move_path(from: &Path, to: &Path) -> Result<(), AppError> {
    if from.is_file() {
        clear_readonly(from);
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        copy_dir(from, to)?;
        std::fs::remove_dir_all(from)?;
    } else {
        std::fs::copy(from, to)?;
        std::fs::remove_file(from)?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), AppError> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                total += dir_size(&entry_path);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_rules() -> Vec<ProtectionRuleInfo> {
        snapshot::default_rule_list()
    }

    fn violation(path: &str) -> Option<String> {
        protection_violation_with_rules(&default_rules(), Path::new(path))
    }

    #[test]
    fn protection_rules_block_sensitive_paths() {
        assert!(violation("C:\\Windows\\System32\\x.dll").is_some());
        assert!(violation("C:\\Program Files\\App\\a.exe").is_some());
        assert!(violation("C:\\Program Files (x86)\\b.exe").is_some());
        assert!(violation("D:\\work\\.env").is_some());
        assert!(violation("D:\\work\\repo\\.git\\config").is_some());
        assert!(violation("C:\\Users\\X\\.ssh\\id_rsa").is_some());
        assert!(violation("D:\\work\\notes.txt").is_none());
        assert!(violation("E:\\X\\Desktop\\AI-Out put\\output\\a.jsonl").is_none());
    }

    #[test]
    fn protection_rules_respect_enabled_flag_and_custom_rules() {
        let mut rules = default_rules();
        // Disabling the .env rule lets the file through.
        for rule in rules.iter_mut() {
            if rule.id == "rule-env-files" {
                rule.enabled = false;
            }
        }
        assert!(protection_violation_with_rules(&rules, Path::new("D:\\work\\.env")).is_none());

        // Custom extension rule.
        let mut extra = default_rules();
        extra.push(ProtectionRuleInfo {
            id: "rule-custom".to_string(),
            name: "日志文件".to_string(),
            rule_type: "extension".to_string(),
            pattern: ".log".to_string(),
            enabled: true,
            priority: 5,
            description: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
        });
        assert!(protection_violation_with_rules(&extra, Path::new("D:\\work\\app.log")).is_some());
        assert!(protection_violation_with_rules(&extra, Path::new("D:\\work\\app.txt")).is_none());

        // Custom path prefix rule with env token.
        let mut custom_prefix = default_rules();
        custom_prefix.push(ProtectionRuleInfo {
            id: "rule-docs".to_string(),
            name: "文档目录".to_string(),
            rule_type: "path_prefix".to_string(),
            pattern: "D:\\Keep".to_string(),
            enabled: true,
            priority: 7,
            description: String::new(),
            created_at: String::new(),
            updated_at: String::new(),
        });
        assert!(protection_violation_with_rules(&custom_prefix, Path::new("D:\\Keep\\a.txt")).is_some());
        assert!(protection_violation_with_rules(&custom_prefix, Path::new("D:\\Keep2\\a.txt")).is_none());
    }

    #[test]
    fn drive_root_rule_only_covers_direct_children() {
        let rules = default_rules();
        // Direct child of C:\ is protected by the "系统盘根目录" rule.
        assert!(protection_violation_with_rules(&rules, Path::new("C:\\pagefile.sys")).is_some());
        // Files in a sub-folder of C:\ are NOT blocked by that rule.
        assert!(protection_violation_with_rules(&rules, Path::new("C:\\Users\\X\\.dsh\\session.json")).is_none());
    }
}