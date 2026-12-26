//! Unified deletion engine shared by single, batch and agent-level deletion.
//!
//! Flow: request → backend re-validation of every object → relation/protection
//! analysis → real preview → per-item execution (quarantine or permanent) →
//! per-item result rows in `deletion_task_items` + one `deletion_tasks` row
//! (also used as the deletion history) → snapshot refresh.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::params;
use uuid::Uuid;

use crate::errors::AppError;
use crate::models::deletion::{
    DeletionItem, DeletionPreview, DeletionRequest, DeletionTask, RestoreConflict, RestoreManyResult,
};
use crate::services::{dir_size, is_file_in_use, move_path, AppState};
use crate::utils::time::now_iso8601;

/// Session source formats whose files Aster knows how to remove safely.
const VERIFIED_SESSION_FORMATS: [&str; 7] = [
    "codex-rollout-jsonl",
    "workbuddy-jsonl",
    "dsh-session-cache",
    "claude-code-jsonl",
    "doubao-chat",
    "doubao-agent-session",
    "custom-file",
];
const MAX_TARGETS: usize = 5000;
const MAX_REPORTED_ITEMS: usize = 400;

struct Planned {
    item: DeletionItem,
    artifact_paths: Vec<String>,
    workspace_dir: Option<PathBuf>,
    /// Client session source file + DSH session uuid for inline quarantine/purge.
    session_format: Option<String>,
    session_uuid: Option<String>,
}

struct Plan {
    items: Vec<Planned>,
    warnings: Vec<String>,
}

fn new_item(kind: &str, id: &str, mode: &str) -> DeletionItem {
    DeletionItem {
        object_type: kind.to_string(),
        object_id: id.to_string(),
        label: String::new(),
        agent_id: None,
        agent_name: None,
        workspace_id: None,
        workspace_name: None,
        path: None,
        mode: mode.to_string(),
        state: "ready".to_string(),
        error: None,
        size_bytes: 0,
        file_count: 0,
    }
}

fn exclude(item: &mut DeletionItem, reason: &str) {
    item.state = "excluded".to_string();
    item.error = Some(reason.to_string());
}

fn count_files(path: &Path) -> usize {
    let mut total = 0usize;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                total += count_files(&entry_path);
            } else {
                total += 1;
            }
        }
    }
    total
}

/// Guards for workspace directory deletion. Returns the canonical path or a
/// human-readable reason why the directory must not be touched. Protection is
/// evaluated against the database rules passed in (`AppState::protection_rules`).
pub(crate) fn validate_workspace_path(
    path: &Path,
    rules: &[crate::models::environment::ProtectionRuleInfo],
) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err("工作区路径不存在或无法访问".to_string());
    }
    let canonical = path.canonicalize().map_err(|_| "无法解析工作区路径".to_string())?;
    if !canonical.is_dir() {
        return Err("工作区路径不是目录".to_string());
    }
    if let Some(reason) = crate::services::protection_violation_with_rules(rules, &canonical) {
        return Err(format!("受保护：{reason}"));
    }
    // Refuse drive roots and first-level directories (e.g. D:\Projects).
    let depth = canonical.components().count();
    if depth < 3 {
        return Err("拒绝删除磁盘根目录或一级目录".to_string());
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        if let Ok(home) = PathBuf::from(home).canonicalize() {
            if canonical == home {
                return Err("拒绝删除用户主目录".to_string());
            }
            if home.starts_with(&canonical) {
                return Err("拒绝删除包含用户主目录的上级目录".to_string());
            }
        }
    }
    Ok(canonical)
}

impl AppState {
    fn build_plan(&self, request: &DeletionRequest) -> Result<Plan, AppError> {
        let mode = match request.mode.as_str() {
            "quarantine" | "purge" => request.mode.clone(),
            _ => return Err(AppError::InvalidInput("未知的处理方式（应为 quarantine 或 purge）".to_string())),
        };
        if request.targets.is_empty() {
            return Err(AppError::InvalidInput("没有选择任何要删除的对象".to_string()));
        }
        if request.targets.len() > MAX_TARGETS {
            return Err(AppError::InvalidInput(format!(
                "一次最多处理 {MAX_TARGETS} 个对象，请分批操作"
            )));
        }
        let snapshot = self.snapshot(false)?;
        let sessions: HashMap<&str, &crate::models::environment::SessionInfo> =
            snapshot.sessions.iter().map(|s| (s.id.as_str(), s)).collect();
        let artifacts: HashMap<&str, &crate::models::environment::ArtifactInfo> =
            snapshot.artifacts.iter().map(|a| (a.id.as_str(), a)).collect();
        let workspaces: HashMap<&str, &crate::models::environment::WorkspaceInfo> =
            snapshot.workspaces.iter().map(|w| (w.id.as_str(), w)).collect();
        let agent_names: HashMap<&str, &str> =
            snapshot.agents.iter().map(|a| (a.id.as_str(), a.name.as_str())).collect();

        let mut items: Vec<Planned> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let mut touched_agents: Vec<String> = Vec::new();
        let mut artifact_for_session: Vec<&crate::models::environment::ArtifactInfo> = Vec::new();
        if request.include_artifacts {
            artifact_for_session = snapshot
                .artifacts
                .iter()
                .filter(|a| a.session_id.as_deref().map(|sid| request.targets.iter().any(|t| t.kind == "session" && t.id == sid)).unwrap_or(false))
                .collect();
        }

        for target in &request.targets {
            match target.kind.as_str() {
                "session" => {
                    let mut item = new_item("session", &target.id, &mode);
                    let mut src_session: Option<(String, Option<String>)> = None;
                    match sessions.get(target.id.as_str()) {
                        None => exclude(&mut item, "会话不存在或已被删除"),
                        Some(session) => {
                            item.label = session.title.clone();
                            item.agent_id = session.agent_id.clone();
                            item.agent_name = session.agent_id.as_ref().and_then(|id| agent_names.get(id.as_str()).map(|n| n.to_string()));
                            item.workspace_id = session.workspace_id.clone();
                            item.path = session.source_path.clone();
                            src_session = Some((session.source_format.clone(), session.source_session_id.clone()));
                            if let Some(agent) = &session.agent_id {
                                if !touched_agents.contains(agent) { touched_agents.push(agent.clone()); }
                            }
                            let verified = VERIFIED_SESSION_FORMATS.contains(&session.source_format.as_str());
                            let source = session.source_path.as_deref().map(Path::new);
                            if !verified {
                                exclude(&mut item, "该客户端会话格式尚未验证适配器，无法安全处理客户端数据");
                            } else if let Some(source) = source.filter(|p| p.is_file() || p.is_dir()) {
                                if let Some(reason) = self.protection_violation(source) {
                                    exclude(&mut item, &format!("受保护：{reason}"));
                                } else if source.is_dir() {
                                    item.size_bytes += dir_size(source) as i64;
                                    item.file_count += count_files(source) as i64;
                                } else {
                                    item.size_bytes += std::fs::metadata(source).map(|m| m.len() as i64).unwrap_or(0);
                                    item.file_count += 1;
                                }
                            } else {
                                exclude(&mut item, "无法确认客户端会话文件路径");
                            }
                            if request.include_artifacts {
                                for artifact in artifact_for_session.iter().filter(|a| a.session_id.as_deref() == Some(target.id.as_str())) {
                                    let path = Path::new(&artifact.path);
                                    if !path.is_file() { warnings.push(format!("已跳过不存在的产物：{}", artifact.path)); continue; }
                                    if let Some(reason) = self.protection_violation(path) { warnings.push(format!("已跳过受保护产物 {}：{reason}", artifact.path)); continue; }
                                    item.size_bytes += artifact.size_bytes as i64;
                                    item.file_count += 1;
                                }
                            }
                        }
                    }
                    let artifact_paths: Vec<String> = if request.include_artifacts {
                        artifact_for_session.iter()
                            .filter(|a| a.session_id.as_deref() == Some(target.id.as_str()))
                            .filter(|a| self.protection_violation(Path::new(&a.path)).is_none())
                            .map(|a| a.path.clone())
                            .filter(|p| Path::new(p).is_file())
                            .collect()
                    } else { Vec::new() };
                    let (fmt, uuid) = match src_session { Some((f, u)) => (Some(f), u), None => (None, None) };
                    items.push(Planned { item, artifact_paths, workspace_dir: None, session_format: fmt, session_uuid: uuid });
                }
                "artifact" => {
                    let mut item = new_item("artifact", &target.id, &mode);
                    match artifacts.get(target.id.as_str()) {
                        None => exclude(&mut item, "产物不存在或尚未被识别"),
                        Some(artifact) => {
                            item.label = artifact.name.clone();
                            item.agent_id = artifact.agent_id.clone();
                            item.agent_name = artifact.agent_id.as_ref().and_then(|id| agent_names.get(id.as_str()).map(|n| n.to_string()));
                            item.workspace_id = artifact.workspace_id.clone();
                            item.path = Some(artifact.path.clone());
                            let path = Path::new(&artifact.path);
                            if !path.is_file() {
                                exclude(&mut item, "文件不存在或无法访问");
                            } else if let Some(reason) = self.protection_violation(path) {
                                exclude(&mut item, &format!("受保护：{reason}"));
                            } else if is_file_in_use(path) {
                                exclude(&mut item, "文件正在被使用");
                            } else {
                                item.size_bytes = artifact.size_bytes as i64;
                                item.file_count = 1;
                                if let Some(agent) = &artifact.agent_id {
                                    if !touched_agents.contains(agent) {
                                        touched_agents.push(agent.clone());
                                    }
                                }
                            }
                        }
                    }
                    items.push(Planned { item, artifact_paths: Vec::new(), workspace_dir: None, session_format: None, session_uuid: None });
                }
                "workspace" => {
                    let mut item = new_item("workspace", &target.id, &mode);
                    match workspaces.get(target.id.as_str()) {
                        None => exclude(&mut item, "工作区不存在或已被移除"),
                        Some(workspace) => {
                            item.label = workspace.name.clone();
                            item.path = Some(workspace.path.clone());
                            item.workspace_id = Some(workspace.id.clone());
                            item.workspace_name = Some(workspace.name.clone());
                            item.agent_id = workspace.agent_ids.first().cloned();
                            item.agent_name = item.agent_id.as_ref().and_then(|id| agent_names.get(id.as_str()).map(|n| n.to_string()));
                            for agent in &workspace.agent_ids {
                                if !touched_agents.contains(agent) {
                                    touched_agents.push(agent.clone());
                                }
                            }
                            match validate_workspace_path(
                                Path::new(&workspace.path),
                                &self.protection_rules().unwrap_or_default(),
                            ) {
                                Err(reason) => exclude(&mut item, &reason),
                                Ok(canonical) => {
                                    item.size_bytes = dir_size(&canonical) as i64;
                                    item.file_count = count_files(&canonical) as i64;
                                    items.push(Planned { item, artifact_paths: Vec::new(), workspace_dir: Some(canonical), session_format: None, session_uuid: None });
                                    continue;
                                }
                            }
                        }
                    }
                    items.push(Planned { item, artifact_paths: Vec::new(), workspace_dir: None, session_format: None, session_uuid: None });
                }
                "agent" => {
                    let mut item = new_item("agent", &target.id, &mode);
                    item.agent_id = Some(target.id.clone());
                    item.agent_name = agent_names.get(target.id.as_str()).map(|n| n.to_string());
                    item.label = item.agent_name.clone().unwrap_or_else(|| target.id.clone());
                    exclude(
                        &mut item,
                        "Agent 关联数据由本机扫描生成，没有可单独删除的存储；不会删除客户端程序、配置或账号数据。请分别选择会话 / 产物 / 工作区",
                    );
                    items.push(Planned { item, artifact_paths: Vec::new(), workspace_dir: None, session_format: None, session_uuid: None });
                }
                other => return Err(AppError::InvalidInput(format!("未知的对象类型：{other}"))),
            }
        }

        for agent_id in &touched_agents {
            if let Some(agent) = snapshot.agents.iter().find(|a| &a.id == agent_id) {
                if !agent.instances.is_empty() {
                    warnings.push(format!("Agent「{}」当前正在运行，请确认后再删除其数据（不会强制结束进程）", agent.name));
                }
            }
        }
        Ok(Plan { items, warnings })
    }

    /// Real preview computed from live data — never hard-coded or guessed.
    pub fn deletion_preview(&self, request: &DeletionRequest) -> Result<DeletionPreview, AppError> {
        let plan = self.build_plan(request)?;
        let mut preview = DeletionPreview {
            mode: request.mode.clone(),
            session_count: 0,
            artifact_count: 0,
            workspace_count: 0,
            file_count: 0,
            bytes: 0,
            ready_count: 0,
            excluded_count: 0,
            items: Vec::new(),
            warnings: plan.warnings.clone(),
        };
        for planned in &plan.items {
            let item = &planned.item;
            match item.object_type.as_str() {
                "session" => preview.session_count += 1,
                "artifact" => preview.artifact_count += 1,
                "workspace" => preview.workspace_count += 1,
                _ => {}
            }
            if item.state == "excluded" {
                preview.excluded_count += 1;
            } else {
                preview.ready_count += 1;
                preview.file_count += item.file_count as usize;
                preview.bytes += item.size_bytes;
            }
        }
        preview.items = plan.items.iter().map(|p| p.item.clone()).collect();
        Ok(preview)
    }

    fn record_item(&self, task_id: &str, item: &DeletionItem) {
        let now = now_iso8601();
        let _ = self.database.with_connection(|conn| {
            conn.execute(
                "INSERT INTO deletion_task_items
                    (task_id, object_type, object_id, agent_id, label, path, mode, state, error, size_bytes, created_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    task_id,
                    item.object_type,
                    item.object_id,
                    item.agent_id,
                    item.label,
                    item.path,
                    item.mode,
                    item.state,
                    item.error,
                    item.size_bytes,
                    now,
                    if item.state == "pending" { None } else { Some(now.clone()) }
                ],
            )?;
            Ok(())
        });
    }

    /// Executes a deletion request item by item, recording each result. A
    /// failure never stops the rest of the batch and never pretends success.
    pub fn deletion_execute(&self, request: &DeletionRequest) -> Result<DeletionTask, AppError> {
        let plan = self.build_plan(request)?;
        let task_id = format!("del-{}", Uuid::new_v4().simple());
        let now = now_iso8601();
        let kind = if plan.items.len() > 1 { "batch" } else { "single" };
        let request_json = serde_json::to_string(&serde_json::json!({
            "targets": request.targets, "includeArtifacts": request.include_artifacts, "mode": request.mode
        }))?;
        let total = plan.items.len() as i64;
        self.database.with_connection(|conn| {
            conn.execute(
                "INSERT INTO deletion_tasks (id, kind, mode, status, created_at, total, request_json)
                 VALUES (?1, ?2, ?3, 'running', ?4, ?5, ?6)",
                params![task_id, kind, request.mode, now, total, request_json],
            )?;
            Ok(())
        })?;

        let mut completed = 0i64;
        let mut failed = 0i64;
        let mut excluded = 0i64;
        let mut bytes = 0i64;

        for planned in &plan.items {
            let mut item = planned.item.clone();
            if item.state == "excluded" {
                excluded += 1;
                self.record_item(&task_id, &item);
                continue;
            }
            match self.execute_item(&planned, &request.mode) {
                Ok(()) => {
                    item.state = "done".to_string();
                    completed += 1;
                    bytes += item.size_bytes;
                }
                Err(error) => {
                    item.state = "failed".to_string();
                    item.error = Some(error);
                    failed += 1;
                }
            }
            self.record_item(&task_id, &item);
        }

        let status = if failed == 0 {
            "completed"
        } else if completed == 0 && excluded == 0 {
            "failed"
        } else {
            "partially_completed"
        };
        let finished = now_iso8601();
        self.database.with_connection(|conn| {
            conn.execute(
                "UPDATE deletion_tasks
                    SET status = ?2, finished_at = ?3, completed = ?4, failed = ?5, excluded = ?6, bytes = ?7, message = ?8
                  WHERE id = ?1",
                params![task_id, status, finished, completed, failed, excluded, bytes, plan.warnings.join("；")],
            )?;
            Ok(())
        })?;
        let task = self.deletion_task(&task_id)?;
        // Update the cached scan in place (no rescan, no nested snapshot): only
        // items that actually succeeded are dropped from the in-memory index.
        {
            let mut guard = self
                .scan
                .lock()
                .map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))?;
            if let Some(base) = guard.as_mut() {
                for item in task.items.iter().filter(|item| item.state == "done" && item.object_type == "session") {
                    base.sessions.retain(|session| session.id != item.object_id);
                    base.artifacts
                        .retain(|artifact| artifact.session_id.as_deref() != Some(item.object_id.as_str()));
                }
                for item in task.items.iter().filter(|item| item.state == "done" && item.object_type == "workspace") {
                    base.workspaces.retain(|workspace| workspace.id != item.object_id);
                    base.artifacts
                        .retain(|artifact| artifact.workspace_id.as_deref() != Some(item.object_id.as_str()));
                }
            }
        }
        Ok(task)
    }

    fn execute_item(&self, planned: &Planned, mode: &str) -> Result<(), String> {
        let item = &planned.item;
        match item.object_type.as_str() {
            "session" => {
                if mode == "quarantine" {
                    if self.delete_session_quiet(&item.object_id).is_err() {
                        // Source file already gone → drop only the index row.
                        self.forget_session(&item.object_id).map_err(|e| e.to_string())?;
                    }
                } else if self.purge_session_quiet(&item.object_id).is_err() {
                    self.forget_session(&item.object_id).map_err(|e| e.to_string())?;
                }
                for path in &planned.artifact_paths {
                    if self.file_action_core(path, mode).is_err() && !Path::new(path).exists() {
                        self.forget_session(&item.object_id).map_err(|e| e.to_string())?;
                    }
                }
                Ok(())
            }
            "artifact" => {
                let path = item.path.as_deref().ok_or_else(|| "缺少文件路径".to_string())?;
                self.file_action_core(path, mode).map_err(|e| e.to_string())?;
                Ok(())
            }
            "workspace" => {
                let dir = planned.workspace_dir.as_deref().ok_or_else(|| "缺少工作区路径".to_string())?;
                if mode == "purge" {
                    std::fs::remove_dir_all(dir).map_err(|e| format!("永久删除目录失败：{e}"))?;
                    Ok(())
                } else {
                    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "workspace".to_string());
                    let container = self.paths.quarantine_dir.join("workspaces").join(format!("{stamp}-{name}"));
                    std::fs::create_dir_all(&container).map_err(|e| format!("创建隔离目录失败：{e}"))?;
                    let target = container.join(&name);
                    move_path(dir, &target).map_err(|e| format!("移入隔离区失败：{e}"))?;
                    let now = now_iso8601();
                    let record_id = format!("qw-{stamp}-{}", &Uuid::new_v4().simple().to_string()[..6]);
                    let size = dir_size(&target) as i64;
                    let original = dir.to_string_lossy().to_string();
                    self.database
                        .with_connection(|conn| {
                            conn.execute(
                                "INSERT INTO quarantine
                                    (id, original_path, quarantine_path, size_bytes, sha256, reason, state, quarantined_at, restored_at, metadata_json)
                                 VALUES (?1, ?2, ?3, ?4, NULL, ?5, 'quarantined', ?6, NULL, '{}')",
                                params![record_id, original, container.to_string_lossy().to_string(), size, format!("用户删除工作区：{name}"), now],
                            )?;
                            Ok(())
                        })
                        .map_err(|e| e.to_string())?;
                    Ok(())
                }
            }
            _ => Err("不支持的对象类型".to_string()),
        }
    }

    /// Loads one persisted task with its item list.
    pub fn deletion_task(&self, task_id: &str) -> Result<DeletionTask, AppError> {
        let task = self.database.with_connection(|conn| {
            let found = conn
                .query_row(
                    "SELECT id, kind, mode, status, created_at, finished_at, total, completed, failed, excluded, bytes, message
                       FROM deletion_tasks WHERE id = ?1",
                    params![task_id],
                    |row| {
                        Ok(DeletionTask {
                            id: row.get(0)?,
                            kind: row.get(1)?,
                            mode: row.get(2)?,
                            status: row.get(3)?,
                            created_at: row.get(4)?,
                            finished_at: row.get(5)?,
                            total: row.get(6)?,
                            completed: row.get(7)?,
                            failed: row.get(8)?,
                            excluded: row.get(9)?,
                            bytes: row.get(10)?,
                            message: row.get(11)?,
                            items: Vec::new(),
                        })
                    },
                )
                .map_err(|_| AppError::InvalidInput(format!("删除任务不存在：{task_id}")))?;
            let mut items: Vec<DeletionItem> = Vec::new();
            let mut stmt = conn.prepare(
                "SELECT object_type, object_id, label, agent_id, path, mode, state, error, size_bytes
                   FROM deletion_task_items WHERE task_id = ?1 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![task_id], |row| {
                Ok(DeletionItem {
                    object_type: row.get(0)?,
                    object_id: row.get(1)?,
                    label: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    agent_id: row.get(3)?,
                    agent_name: None,
                    workspace_id: None,
                    workspace_name: None,
                    path: row.get(4)?,
                    mode: row.get(5)?,
                    state: row.get(6)?,
                    error: row.get(7)?,
                    size_bytes: row.get(8)?,
                    file_count: 0,
                })
            })?;
            for row in rows {
                items.push(row?);
            }
            Ok((found, items))
        })?;
        let (mut task, items) = task;
        task.items = items;
        Ok(task)
    }

    /// Deletion history: latest tasks with their items.
    pub fn deletion_tasks(&self) -> Result<Vec<DeletionTask>, AppError> {
        let ids: Vec<String> = self.database.with_connection(|conn| {
            let mut stmt = conn.prepare("SELECT id FROM deletion_tasks ORDER BY created_at DESC, id DESC LIMIT 50")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row?);
            }
            Ok(ids)
        })?;
        let mut tasks = Vec::new();
        for id in ids {
            if let Ok(task) = self.deletion_task(&id) {
                tasks.push(task);
            }
        }
        Ok(tasks)
    }

    /// Retries ONLY the failed items of a task; succeeded items are untouched.
    pub fn deletion_retry(&self, task_id: &str) -> Result<DeletionTask, AppError> {
        let task = self.deletion_task(task_id)?;
        let mut targets = Vec::new();
        for item in task.items.iter().filter(|item| item.state == "failed") {
            targets.push(crate::models::deletion::DeletionTarget {
                kind: item.object_type.clone(),
                id: item.object_id.clone(),
                agent_id: item.agent_id.clone(),
            });
        }
        if targets.is_empty() {
            return Err(AppError::InvalidInput("该任务没有可重试的失败项".to_string()));
        }
        self.deletion_execute(&DeletionRequest {
            targets,
            include_artifacts: false,
            mode: task.mode.clone(),
        })
    }

    /// Restores several quarantine records; conflicting targets are skipped and
    /// reported, never overwritten, and their quarantined copies stay intact.
    pub fn quarantine_restore_many(&self, ids: &[String]) -> Result<RestoreManyResult, AppError> {
        let mut result = RestoreManyResult { restored: Vec::new(), conflicts: Vec::new(), failed: Vec::new() };
        let mut any = false;
        for id in ids {
            let record: Option<(String, String, String)> = self.database.with_connection(|conn| {
                let found = conn
                    .query_row(
                        "SELECT original_path, quarantine_path, state FROM quarantine WHERE id = ?1",
                        params![id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .ok();
                Ok(found)
            })?;
            let Some((original, stored, state)) = record else {
                result.conflicts.push(RestoreConflict { id: id.clone(), reason: "隔离记录不存在".to_string() });
                continue;
            };
            if state != "quarantined" {
                result.conflicts.push(RestoreConflict { id: id.clone(), reason: "该记录不是「已隔离」状态".to_string() });
                continue;
            }
            let folder = Path::new(&stored);
            let items: Vec<&str> = original.split(" | ").collect();
            let mut conflict: Option<String> = None;
            if items.iter().any(|item| Path::new(item).exists()) {
                conflict = Some("原始路径已存在同名文件/目录（不会覆盖）".to_string());
            }
            if conflict.is_none() {
                for item in &items {
                    let Some(name) = Path::new(item).file_name() else { continue };
                    if !folder.join(name).exists() {
                        conflict = Some(format!("隔离副本缺失：{}", name.to_string_lossy()));
                        break;
                    }
                }
            }
            if let Some(reason) = conflict {
                result.conflicts.push(RestoreConflict { id: id.clone(), reason });
                continue;
            }
            let mut error: Option<String> = None;
            for item in &items {
                let Some(name) = Path::new(item).file_name() else { continue };
                let source = folder.join(name);
                if !source.exists() {
                    continue;
                }
                if let Some(parent) = Path::new(item).parent() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        error = Some(e.to_string());
                        break;
                    }
                }
                if let Err(e) = move_path(&source, Path::new(item)) {
                    error = Some(e.to_string());
                    break;
                }
            }
            match error {
                Some(message) => result.failed.push(RestoreConflict { id: id.clone(), reason: message }),
                None => {
                    let now = now_iso8601();
                    self.database.with_connection(|conn| {
                        conn.execute("UPDATE quarantine SET state = 'restored', restored_at = ?2 WHERE id = ?1", params![id, now])?;
                        Ok(())
                    })?;
                    result.restored.push(id.clone());
                    any = true;
                }
            }
        }
        if any {
            // A restored session must become visible again on the forced rescan.
            self.clear_deleted_sessions();
            *self.scan.lock().map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))? = None;
            self.snapshot(false)?;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_guard_rejects_shallow_and_missing_paths() {
        let rules = crate::services::snapshot::default_rule_list();
        assert!(validate_workspace_path(Path::new("Z:\\definitely\\missing\\dir"), &rules).is_err());
        // A drive root / first-level directory must never be deletable.
        assert!(validate_workspace_path(Path::new("C:\\"), &rules).is_err());
        assert!(validate_workspace_path(Path::new("C:\\Users"), &rules).is_err());
        // System directories are protected.
        assert!(validate_workspace_path(Path::new("C:\\Windows\\System32"), &rules).is_err());
    }
}
