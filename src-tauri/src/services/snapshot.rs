//! Snapshot composition: live scan + persistent user overrides.
//!
//! The `sessions` / `agents` / `workspaces` tables act as the live index:
//! every scan upserts what it discovered while *preserving* user overrides
//! (favorite, tags, manual attribution, manual workspace link). Attribution
//! history is stored in `session_attribution_history`. Nothing here deletes
//! rows: a session that disappears from disk simply stops appearing in the
//! live snapshot, while its override row remains for later.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::database::Database;
use crate::errors::AppError;
use crate::models::domain::{
    AgentActivityState, AttributionSource, SessionAttribution, SessionContentSupport,
    SessionRecognitionStatus, SessionSourceStatus, WorkspaceLinkSource,
};
use crate::models::environment::{
    ActivityInfo, AgentInfo, AssignRequest, AttributionHistoryEntry,
    EnvironmentSnapshot, InstanceInfo, LinkWorkspaceRequest, ProtectionRuleInfo, QuarantineItemInfo,
    RelationInfo, SessionInfo, WorkspaceInfo,
};
use crate::services::scan::{self, BaseScan, PRODUCTS};
use crate::utils::time::now_iso8601;

/// Built-in protection rules seeded on first start (config, not demo data).
pub(crate) const DEFAULT_RULES: &[(&str, &str, &str, &str, i64, &str)] = &[
    ("rule-windows", "Windows 系统目录", "path_prefix", "C:\\Windows", 10, "禁止触碰 Windows 系统目录"),
    ("rule-program-files", "Program Files", "path_prefix", "C:\\Program Files", 20, "禁止触碰已安装程序目录"),
    ("rule-program-files-x86", "Program Files (x86)", "path_prefix", "C:\\Program Files (x86)", 30, "禁止触碰 32 位程序目录"),
    ("rule-user-ssh", "SSH 密钥目录", "path_prefix", "%USERPROFILE%\\.ssh", 40, "保护 SSH 密钥与配置"),
    ("rule-env-files", ".env 文件", "glob", "**/.env", 50, "保护环境变量与密钥文件"),
    ("rule-git-dir", "Git 元数据", "glob", "**/.git/**", 60, "保护版本库元数据"),
    ("rule-system-drive", "系统盘根目录", "path_prefix", "C:\\", 90, "默认不触碰系统盘根目录"),
];

/// Built-in rules as plain DTOs (test helper / fallback when the table is
/// somehow unavailable).
#[cfg(test)]
pub(crate) fn default_rule_list() -> Vec<ProtectionRuleInfo> {
    let now = "1970-01-01T00:00:00Z".to_string();
    DEFAULT_RULES
        .iter()
        .map(|(id, name, rule_type, pattern, priority, description)| ProtectionRuleInfo {
            id: id.to_string(),
            name: name.to_string(),
            rule_type: rule_type.to_string(),
            pattern: pattern.to_string(),
            enabled: true,
            priority: *priority,
            description: description.to_string(),
            created_at: now.clone(),
            updated_at: now.clone(),
        })
        .collect()
}

/// Seeds the built-in protection rules when the table is empty.
pub fn ensure_default_rules(db: &Database) -> Result<(), AppError> {
    db.with_connection(|conn| {
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM protection_rules", [], |row| row.get(0))?;
        if count > 0 {
            return Ok(());
        }
        let now = now_iso8601();
        let tx = conn.transaction()?;
        for (id, name, rule_type, pattern, priority, description) in DEFAULT_RULES {
            tx.execute(
                "INSERT OR IGNORE INTO protection_rules
                    (id, name, rule_type, pattern, enabled, priority, description, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?7)",
                params![id, name, rule_type, pattern, priority, description, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    })
}

/// Syncs the live scan into the index tables and composes the full snapshot
/// (live data + overrides).
pub fn compose(db: &Database, base: &BaseScan) -> Result<EnvironmentSnapshot, AppError> {
    db.with_connection(|conn| compose_inner(conn, base))
}

fn compose_inner(conn: &mut Connection, base: &BaseScan) -> Result<EnvironmentSnapshot, AppError> {
    let now = now_iso8601();

    // Detected products: any product with at least one session or instance.
    let mut detected: HashSet<String> = HashSet::new();
    for session in &base.sessions {
        if let Some(agent_id) = &session.agent_id {
            detected.insert(agent_id.clone());
        }
    }
    for instance in &base.instances {
        detected.insert(instance.agent_id.clone());
    }
    for product_id in &base.installed {
        detected.insert(product_id.clone());
    }

    // ---- sync index (preserving user overrides) ----
    {
        let tx = conn.transaction()?;
        for product in PRODUCTS.iter().filter(|product| detected.contains(product.id)) {
            let exe: Option<String> = base
                .instances
                .iter()
                .find(|instance| instance.agent_id == product.id)
                .and_then(|instance| instance.executable_path.clone());
            tx.execute(
                "INSERT INTO agents (id, name, vendor, adapter_id, executable_path, metadata_json, created_at, updated_at, icon_key, product_key)
                 VALUES (?1, ?2, ?3, ?4, ?5, '{}', ?6, ?6, ?7, NULL)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   vendor = excluded.vendor,
                   adapter_id = excluded.adapter_id,
                   executable_path = excluded.executable_path,
                   icon_key = excluded.icon_key,
                   updated_at = excluded.updated_at",
                params![product.id, product.name, product.vendor, product.adapter_id, exe, now, product.icon_key],
            )?;
        }

        for workspace in &base.workspaces {
            tx.execute(
                "INSERT INTO workspaces (id, name, path, normalized_path, first_seen_at, last_seen_at, metadata_json, source, path_accessible)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, '{}', 'metadata', ?6)
                 ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   path = excluded.path,
                   normalized_path = excluded.normalized_path,
                   path_accessible = excluded.path_accessible,
                   last_seen_at = excluded.last_seen_at,
                   source = excluded.source",
                params![
                    workspace.id,
                    workspace.name,
                    workspace.path,
                    scan::normalize_path(&workspace.path),
                    now,
                    if workspace.path_accessible { 1 } else { 0 }
                ],
            )?;
        }

        for session in &base.sessions {
            let tokens = session.token_count.unwrap_or(0);
            let evidence = serde_json::to_string(&session.attribution_evidence).unwrap_or_else(|_| "[]".to_string());
            tx.execute(
                "INSERT INTO sessions (
                    id, agent_id, process_instance_id, workspace_id, title, source_format, source_path,
                    started_at, last_activity_at, message_count, metadata_json,
                    attribution, attribution_source, attribution_confidence, workspace_source, session_status, is_favorite, tags_json,
                    source_session_id, source_status, source_status_reason, content_support, token_count
                 ) VALUES (
                    ?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                    ?11, ?12, ?13, ?14, ?15, 0, '[]',
                    ?16, ?17, ?18, ?19, ?20
                 )
                 ON CONFLICT(id) DO UPDATE SET
                   agent_id = CASE WHEN sessions.attribution_source = 'manual' THEN sessions.agent_id ELSE excluded.agent_id END,
                   workspace_id = CASE WHEN sessions.workspace_source = 'manual' THEN sessions.workspace_id ELSE excluded.workspace_id END,
                   title = excluded.title,
                   source_format = excluded.source_format,
                   source_path = excluded.source_path,
                   started_at = excluded.started_at,
                   last_activity_at = excluded.last_activity_at,
                   message_count = excluded.message_count,
                   metadata_json = excluded.metadata_json,
                   attribution = CASE WHEN sessions.attribution_source = 'manual' THEN sessions.attribution ELSE excluded.attribution END,
                   attribution_source = CASE WHEN sessions.attribution_source = 'manual' THEN sessions.attribution_source ELSE excluded.attribution_source END,
                   attribution_confidence = CASE WHEN sessions.attribution_source = 'manual' THEN sessions.attribution_confidence ELSE excluded.attribution_confidence END,
                   workspace_source = CASE WHEN sessions.workspace_source = 'manual' THEN sessions.workspace_source ELSE excluded.workspace_source END,
                   session_status = excluded.session_status,
                   source_session_id = excluded.source_session_id,
                   source_status = excluded.source_status,
                   source_status_reason = excluded.source_status_reason,
                   content_support = excluded.content_support,
                   token_count = excluded.token_count",
                params![
                    session.id,
                    session.agent_id,
                    session.workspace_id,
                    session.title,
                    session.source_format,
                    session.source_path,
                    session.started_at,
                    session.last_activity_at,
                    session.message_count,
                    evidence,
                    attribution_str(session.attribution),
                    attribution_source_str(session.attribution_source),
                    session.attribution_confidence,
                    workspace_source_str(session.workspace_source),
                    status_str(session.status),
                    session.source_session_id,
                    source_status_str(session.source_status),
                    session.source_status_reason,
                    content_support_str(session.content_support),
                    tokens,
                ],
            )?;
        }
        tx.commit()?;
    }

    // ---- load overrides ----
    let mut override_map: HashMap<String, Override> = HashMap::new();
    {
        let mut statement = conn.prepare(
            "SELECT id, is_favorite, tags_json, agent_id, workspace_id, attribution_source, workspace_source, attribution_confidence
             FROM sessions",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(Override {
                id: row.get(0)?,
                is_favorite: row.get::<_, i64>(1)? != 0,
                tags_json: row.get(2)?,
                agent_id: row.get(3)?,
                workspace_id: row.get(4)?,
                attribution_source: row.get(5)?,
                workspace_source: row.get(6)?,
                attribution_confidence: row.get(7)?,
            })
        })?;
        for row in rows {
            let value = row?;
            override_map.insert(value.id.clone(), value);
        }
    }

    let mut manual_evidence: HashMap<String, Vec<String>> = HashMap::new();
    {
        let mut statement = conn.prepare(
            "SELECT session_id, evidence_json FROM session_attribution_history
             WHERE actor = 'user' ORDER BY created_at ASC, id ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (session_id, evidence_json) = row?;
            if let Ok(values) = serde_json::from_str::<Vec<String>>(&evidence_json) {
                manual_evidence.insert(session_id, values);
            }
        }
    }

    // ---- compose sessions with overrides ----
    // Stale cwd values from client session logs must never leave a session
    // pointing at a removed workspace: detach them so they surface as 未分组
    // instead of an inaccessible workspace.
    let valid_workspace_ids: HashSet<&str> = base
        .workspaces
        .iter()
        .filter(|seed| seed.path_accessible)
        .map(|seed| seed.id.as_str())
        .collect();
    let mut sessions: Vec<SessionInfo> = base
        .sessions
        .iter()
        .map(|session| {
            let mut composed = session.clone();
            if let Some(over) = override_map.get(&session.id) {
                composed.is_favorite = over.is_favorite;
                composed.tags = parse_tags(&over.tags_json);
                if over.attribution_source == "manual" {
                    if let Some(agent_id) = &over.agent_id {
                        composed.agent_id = Some(agent_id.clone());
                    }
                    if composed.agent_id.is_some() {
                        composed.attribution = SessionAttribution::Attributed;
                    }
                    composed.attribution_source = AttributionSource::Manual;
                    composed.attribution_confidence = over.attribution_confidence;
                    composed.attribution_evidence = manual_evidence
                        .get(&session.id)
                        .cloned()
                        .unwrap_or_else(|| vec!["用户手动关联".to_string()]);
                    composed.recognition_status = SessionRecognitionStatus::Recognized;
                }
                if over.workspace_source == "manual" {
                    composed.workspace_id = over.workspace_id.clone();
                    composed.workspace_source = WorkspaceLinkSource::Manual;
                    composed.workspace_cwd = None;
                }
            }
            if composed
                .workspace_id
                .as_deref()
                .map(|id| !valid_workspace_ids.contains(id))
                .unwrap_or(false)
            {
                composed.workspace_id = None;
                composed.workspace_source = WorkspaceLinkSource::Unknown;
            }
            if composed.agent_id.is_none() {
                composed.attribution = SessionAttribution::Unassigned;
            }
            composed
        })
        .collect();
    sessions.sort_by(|a, b| b.last_activity_at.cmp(&a.last_activity_at));

    // ---- workspaces with derived counts ----
    // Only workspaces whose directory still exists are shown: stale cwd values
    // written by clients into old session logs are not real workspaces.
    let mut workspaces: Vec<WorkspaceInfo> = base
        .workspaces
        .iter()
        .filter(|seed| seed.path_accessible)
        .map(|seed| {
            let related: Vec<&SessionInfo> = sessions
                .iter()
                .filter(|session| session.workspace_id.as_deref() == Some(seed.id.as_str()))
                .collect();
            let mut agent_ids: Vec<String> = Vec::new();
            for session in &related {
                if let Some(agent_id) = &session.agent_id {
                    if !agent_ids.contains(agent_id) {
                        agent_ids.push(agent_id.clone());
                    }
                }
            }
            let first_seen_at = related
                .iter()
                .map(|session| session.started_at.clone())
                .min()
                .unwrap_or_else(|| now.clone());
            let last_seen_at = related
                .iter()
                .map(|session| session.last_activity_at.clone())
                .max()
                .unwrap_or_else(|| now.clone());
            WorkspaceInfo {
                id: seed.id.clone(),
                name: seed.name.clone(),
                path: seed.path.clone(),
                path_accessible: seed.path_accessible,
                first_seen_at,
                last_seen_at,
                session_count: related.len(),
                artifact_count: 0,
                total_size_bytes: 0,
                agent_ids,
            }
        })
        .collect();
    workspaces.sort_by(|a, b| b.last_seen_at.cmp(&a.last_seen_at));

    // ---- agents with instances + derived counts ----
    let mut agents: Vec<AgentInfo> = Vec::new();
    for product in PRODUCTS {
        let instances: Vec<InstanceInfo> = base
            .instances
            .iter()
            .filter(|instance| instance.agent_id == product.id)
            .cloned()
            .collect();
        let agent_sessions: Vec<&SessionInfo> = sessions
            .iter()
            .filter(|session| session.agent_id.as_deref() == Some(product.id))
            .collect();
        let installed = base.installed.iter().any(|id| id == product.id);
        if instances.is_empty() && agent_sessions.is_empty() && !installed {
            continue;
        }
        let session_count = agent_sessions.len();
        let mut workspace_ids: Vec<String> = Vec::new();
        for session in &agent_sessions {
            if let Some(workspace_id) = &session.workspace_id {
                if !workspace_ids.contains(workspace_id) {
                    workspace_ids.push(workspace_id.clone());
                }
            }
        }
        let workspace_count = workspace_ids.len();
        let last_session = agent_sessions
            .iter()
            .map(|session| session.last_activity_at.clone())
            .max();
        let last_instance = instances.iter().map(|instance| instance.started_at.clone()).max();
        let last_activity_at = [last_session, last_instance].into_iter().flatten().max();

        let (activity_state, state_reason) = if instances.iter().any(|instance| instance.is_foreground) {
            (AgentActivityState::Foreground, "检测到正在前台运行的进程".to_string())
        } else if !instances.is_empty() {
            (
                AgentActivityState::Background,
                format!("检测到 {} 个运行中的进程（后台）", instances.len()),
            )
        } else if session_count > 0 {
            (
                AgentActivityState::Exited,
                format!("未检测到运行中的进程；保留 {session_count} 个历史会话"),
            )
        } else if installed {
            (
                AgentActivityState::Exited,
                "已安装客户端，当前未运行；未发现可解析的本地会话".to_string(),
            )
        } else {
            (AgentActivityState::Unknown, "未检测到运行中的进程与会话".to_string())
        };

        agents.push(AgentInfo {
            id: product.id.to_string(),
            name: product.name.to_string(),
            vendor: product.vendor.to_string(),
            icon_key: product.icon_key.to_string(),
            adapter_id: Some(product.adapter_id.to_string()),
            executable_path: instances.first().and_then(|instance| instance.executable_path.clone()),
            description: product.description.to_string(),
            instances,
            activity_state,
            state_reason,
            last_activity_at,
            session_count,
            workspace_count,
            artifact_count: 0,
            workspace_ids,
        });
    }
    agents.sort_by(|a, b| b.last_activity_at.cmp(&a.last_activity_at));

    // ---- relations (always carry evidence) ----
    let agent_names: HashMap<&str, &str> = agents.iter().map(|agent| (agent.id.as_str(), agent.name.as_str())).collect();
    let workspace_map: HashMap<&str, &WorkspaceInfo> = workspaces.iter().map(|workspace| (workspace.id.as_str(), workspace)).collect();
    let mut relations: Vec<RelationInfo> = Vec::new();
    for session in &sessions {
        if let Some(agent_id) = &session.agent_id {
            let agent_name = agent_names.get(agent_id.as_str()).copied().unwrap_or(agent_id.as_str());
            relations.push(RelationInfo {
                id: format!("rel-agent-{}", session.id),
                source_type: "agent".to_string(),
                source_id: agent_id.clone(),
                source_label: agent_name.to_string(),
                target_type: "session".to_string(),
                target_id: session.id.clone(),
                target_label: session.title.clone(),
                relation_type: "agent_session".to_string(),
                confidence: session.attribution_confidence,
                evidence: if session.attribution_evidence.is_empty() {
                    vec!["适配器解析归属".to_string()]
                } else {
                    session.attribution_evidence.clone()
                },
                created_at: session.last_activity_at.clone(),
            });
        }
        if let Some(workspace_id) = &session.workspace_id {
            if let Some(workspace) = workspace_map.get(workspace_id.as_str()) {
                relations.push(RelationInfo {
                    id: format!("rel-ws-{}", session.id),
                    source_type: "session".to_string(),
                    source_id: session.id.clone(),
                    source_label: session.title.clone(),
                    target_type: "workspace".to_string(),
                    target_id: workspace.id.clone(),
                    target_label: workspace.name.clone(),
                    relation_type: "session_workspace".to_string(),
                    confidence: 1.0,
                    evidence: vec![format!("工作目录：{}", workspace.path)],
                    created_at: session.last_activity_at.clone(),
                });
            }
        }
    }

    // ---- activity timeline derived from sessions ----
    let mut activity: Vec<ActivityInfo> = sessions
        .iter()
        .map(|session| {
            let agent_name = session
                .agent_id
                .as_deref()
                .and_then(|id| agent_names.get(id).copied())
                .unwrap_or("未归属");
            let workspace_name = session
                .workspace_id
                .as_deref()
                .and_then(|id| workspace_map.get(id).map(|workspace| workspace.name.as_str()))
                .unwrap_or("未识别工作空间");
            ActivityInfo {
                id: format!("act-{}", session.id),
                timestamp: session.last_activity_at.clone(),
                kind: "session_updated".to_string(),
                title: format!("会话更新：{}", session.title),
                description: format!("{agent_name} · {workspace_name}"),
                agent_id: session.agent_id.clone(),
                session_id: Some(session.id.clone()),
                workspace_id: session.workspace_id.clone(),
                artifact_id: None,
            }
        })
        .collect();
    activity.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    activity.truncate(40);

    // ---- protection rules (config table) ----
    let protection_rules = load_rules(conn)?;
    let quarantine = load_quarantine(conn)?;

    // Artifacts are detected once per full scan (cached in `BaseScan`); compose
    // must NOT re-walk the workspace folders — that took tens of seconds when
    // sessions point at large workspace trees.
    let artifacts = base.artifacts.clone();
    // Sync artifacts into the index and record file activity for them (when
    // the "file activity" monitoring switch is on).
    crate::services::monitor::sync_artifacts_and_events(conn, &artifacts)?;
    Ok(EnvironmentSnapshot {
        scanned_at: base.scanned_at.clone(),
        agents,
        workspaces,
        sessions,
        artifacts,
        relations,
        activity,
        adapters: base.adapters.clone(),
        protection_rules,
        quarantine,
        logos: base.logos.clone(),
    })
}

/// Conservative session-artifact candidates: files inside the session's
/// workspace whose modification time falls inside the session activity window.
/// This is only a weak time clue — `origin` stays `Unknown` and confidence is
/// 0.4, so deletion of these unconfirmed artifacts is always blocked.
pub(crate) fn detect_session_artifacts(base: &BaseScan) -> Vec<crate::models::environment::ArtifactInfo> {
    use chrono::{DateTime, Utc};
    use std::path::PathBuf;

    const MAX_DEPTH: usize = 4;
    const MAX_FILES_PER_SESSION: usize = 20;
    const MAX_TOTAL: usize = 400;
    /// Hard cap on file entries inspected per workspace root: huge workspace
    /// trees (toolchains, caches, webview data) can never stall a scan.
    const MAX_WALK_FILES_PER_WORKSPACE: usize = 40_000;
    const SKIP_DIRS: [&str; 12] = [
        ".git", "node_modules", "target", "dist", ".next", ".venv", "__pycache__", ".dsh",
        "quarantine", ".tools", "cache", "webview2",
    ];

    struct Candidate {
        path: PathBuf,
        name: String,
        size: u64,
        modified: DateTime<Utc>,
        modified_iso: String,
    }

    struct SessionWindow<'a> {
        session: &'a SessionInfo,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    }

    let workspace_paths: HashMap<&str, &str> = base
        .workspaces
        .iter()
        .map(|workspace| (workspace.id.as_str(), workspace.path.as_str()))
        .collect();

    // Group sessions by workspace first: each workspace tree is walked ONCE
    // per detection (previously every session re-walked the whole tree, which
    // froze the app for minutes on workspaces like the project folder).
    let mut by_workspace: HashMap<&str, Vec<SessionWindow>> = HashMap::new();
    let mut workspace_order: Vec<&str> = Vec::new();
    for session in &base.sessions {
        let Some(workspace_id) = session.workspace_id.as_deref() else { continue };
        if !workspace_paths.contains_key(workspace_id) {
            continue;
        }
        let (Ok(start), Ok(end)) = (
            DateTime::parse_from_rfc3339(&session.started_at),
            DateTime::parse_from_rfc3339(&session.last_activity_at),
        ) else {
            continue;
        };
        let start = start.with_timezone(&Utc) - chrono::Duration::seconds(60);
        let end = end.with_timezone(&Utc) + chrono::Duration::minutes(5);
        if !by_workspace.contains_key(workspace_id) {
            workspace_order.push(workspace_id);
        }
        by_workspace
            .entry(workspace_id)
            .or_default()
            .push(SessionWindow { session, start, end });
    }

    let mut out: Vec<crate::models::environment::ArtifactInfo> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for workspace_id in workspace_order {
        if out.len() >= MAX_TOTAL {
            break;
        }
        let Some(windows) = by_workspace.get(workspace_id) else { continue };
        let Some(root) = workspace_paths.get(workspace_id).copied() else { continue };
        let root_path = std::path::Path::new(root);
        if !root_path.is_dir() {
            continue;
        }

        // Single walk of this workspace root, collecting mtime/size candidates.
        let mut candidates: Vec<Candidate> = Vec::new();
        let mut stack: Vec<(PathBuf, usize)> = vec![(root_path.to_path_buf(), 0)];
        let mut visited = 0usize;
        'walk: while let Some((dir, depth)) = stack.pop() {
            if depth > MAX_DEPTH {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let Ok(file_type) = entry.file_type() else { continue };
                // Never follow junctions/symlinks (avoids cycles and leaving the tree).
                if file_type.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if file_type.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if !SKIP_DIRS.contains(&name.as_str()) && depth < MAX_DEPTH {
                        stack.push((path, depth + 1));
                    }
                    continue;
                }
                if !file_type.is_file() {
                    continue;
                }
                visited += 1;
                if visited > MAX_WALK_FILES_PER_WORKSPACE {
                    break 'walk;
                }
                let Ok(meta) = entry.metadata() else { continue };
                // Windows reserved device names (NUL, CON, PRN, AUX, COM1..9,
                // LPT1..9) are not real files: `is_file()` may succeed while
                // every open/delete fails with "file does not exist".
                const RESERVED_STEMS: [&str; 22] = [
                    "nul", "con", "prn", "aux",
                    "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9",
                    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
                ];
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let stem = stem.split('.').next().unwrap_or(&stem).to_string();
                if RESERVED_STEMS.contains(&stem.as_str()) {
                    continue;
                }
                // Never treat Aster's own binary / database / journal files as
                // AI artifacts.
                let lower_name = entry.file_name().to_string_lossy().to_lowercase();
                if matches!(
                    lower_name.as_str(),
                    "aster.exe" | "app.db" | "app.db-wal" | "app.db-shm" | "webview2loader.dll" | "portable.flag"
                ) {
                    continue;
                }
                if meta.len() == 0 || meta.len() > 20 * 1024 * 1024 {
                    continue;
                }
                let Ok(modified) = meta.modified() else { continue };
                let modified: DateTime<Utc> = modified.into();
                candidates.push(Candidate {
                    path,
                    name: entry.file_name().to_string_lossy().to_string(),
                    size: meta.len(),
                    modified_iso: modified.to_rfc3339(),
                    modified,
                });
            }
        }

        // Match the candidates against every session of this workspace.
        for window in windows {
            if out.len() >= MAX_TOTAL {
                break;
            }
            let session = window.session;
            let mut count = 0usize;
            for candidate in &candidates {
                if count >= MAX_FILES_PER_SESSION || out.len() >= MAX_TOTAL {
                    break;
                }
                if candidate.modified < window.start || candidate.modified > window.end {
                    continue;
                }
                let key = format!("{}::{}", session.id, candidate.path.to_string_lossy());
                if !seen.insert(key.clone()) {
                    continue;
                }
                let ext = candidate
                    .path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let kind = match ext.as_str() {
                    "md" | "txt" | "doc" | "docx" | "pdf" => "document",
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "image",
                    "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "cpp" | "css" | "html" | "json" | "toml" | "yaml" | "yml" | "sql" => "code",
                    "csv" | "xlsx" | "xls" | "jsonl" => "data",
                    "zip" | "rar" | "7z" | "tar" | "gz" => "archive",
                    _ => "other",
                };
                let hash = crate::utils::checksum::fnv1a64_hex(key.as_bytes());
                out.push(crate::models::environment::ArtifactInfo {
                    id: format!("artifact:{}:{}", session.id, &hash[..10.min(hash.len())]),
                    name: candidate.name.clone(),
                    path: candidate.path.to_string_lossy().to_string(),
                    kind: kind.to_string(),
                    workspace_id: Some(workspace_id.to_string()),
                    session_id: Some(session.id.clone()),
                    agent_id: session.agent_id.clone(),
                    size_bytes: candidate.size,
                    created_at: candidate.modified_iso.clone(),
                    modified_at: candidate.modified_iso.clone(),
                    origin: crate::models::domain::ArtifactOrigin::Unknown,
                    confidence: 0.4,
                    evidence: vec![
                        "文件修改时间落在该会话的活动时间窗内（时间线索，勾选后才会删除）".to_string(),
                        format!("工作空间：{root}"),
                    ],
                });
                count += 1;
            }
        }
    }
    out
}

fn load_quarantine(conn: &Connection) -> Result<Vec<QuarantineItemInfo>, AppError> {    let mut statement = conn.prepare(
        "SELECT id, original_path, quarantine_path, size_bytes, reason, state, quarantined_at, restored_at
         FROM quarantine ORDER BY quarantined_at DESC, id DESC",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(QuarantineItemInfo {
            id: row.get(0)?,
            original_path: row.get(1)?,
            quarantine_path: row.get(2)?,
            size_bytes: row.get::<_, i64>(3)?.max(0) as u64,
            reason: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            state: row.get(5)?,
            quarantined_at: row.get(6)?,
            restored_at: row.get(7)?,
        })
    })?;
    let mut items = Vec::new();
    for row in rows {
        items.push(row?);
    }
    Ok(items)
}

struct Override {
    id: String,
    is_favorite: bool,
    tags_json: String,
    agent_id: Option<String>,
    workspace_id: Option<String>,
    attribution_source: String,
    workspace_source: String,
    attribution_confidence: f64,
}

pub(crate) fn load_rules(conn: &Connection) -> Result<Vec<ProtectionRuleInfo>, AppError> {
    let mut statement = conn.prepare(
        "SELECT id, name, rule_type, pattern, enabled, priority, description, created_at, updated_at
         FROM protection_rules ORDER BY priority ASC, id ASC",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(ProtectionRuleInfo {
            id: row.get(0)?,
            name: row.get(1)?,
            rule_type: row.get(2)?,
            pattern: row.get(3)?,
            enabled: row.get::<_, i64>(4)? != 0,
            priority: row.get(5)?,
            description: row.get::<_, Option<String>>(6)?.unwrap_or_default(),
            created_at: row.get(7)?,
            updated_at: row.get(8)?,
        })
    })?;
    let mut rules = Vec::new();
    for row in rows {
        rules.push(row?);
    }
    Ok(rules)
}

fn parse_tags(raw: &str) -> Vec<String> {
    let mut tags: Vec<String> = serde_json::from_str::<Vec<String>>(raw).unwrap_or_default();
    tags.retain(|tag| !tag.trim().is_empty());
    tags
}

pub fn sanitize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let trimmed = tag.trim().to_string();
        if !trimmed.is_empty() && !out.contains(&trimmed) {
            out.push(trimmed);
        }
    }
    out
}

fn attribution_str(value: SessionAttribution) -> &'static str {
    match value {
        SessionAttribution::Attributed => "attributed",
        SessionAttribution::Unassigned => "unassigned",
    }
}
fn attribution_source_str(value: AttributionSource) -> &'static str {
    match value {
        AttributionSource::Adapter => "adapter",
        AttributionSource::Manual => "manual",
        AttributionSource::Unknown => "unknown",
    }
}
fn workspace_source_str(value: WorkspaceLinkSource) -> &'static str {
    match value {
        WorkspaceLinkSource::Metadata => "metadata",
        WorkspaceLinkSource::Manual => "manual",
        WorkspaceLinkSource::Unknown => "unknown",
    }
}
fn status_str(value: crate::models::domain::SessionStatus) -> &'static str {
    use crate::models::domain::SessionStatus::*;
    match value {
        Active => "active",
        Idle => "idle",
        Ended => "ended",
        Unknown => "unknown",
    }
}
fn source_status_str(value: SessionSourceStatus) -> &'static str {
    use crate::models::domain::SessionSourceStatus::*;
    match value {
        Available => "available",
        Missing => "missing",
        Unreadable => "unreadable",
        Unsupported => "unsupported",
        Unknown => "unknown",
    }
}
fn content_support_str(value: SessionContentSupport) -> &'static str {
    use crate::models::domain::SessionContentSupport::*;
    match value {
        Supported => "supported",
        Unsupported => "unsupported",
        Unavailable => "unavailable",
    }
}

// ---------------------------------------------------------------------------
// Mutations (persisted overrides + history)
// ---------------------------------------------------------------------------

/// Saves the favorite flag of a session.
pub fn set_favorite(db: &Database, session_id: &str, favorite: bool) -> Result<(), AppError> {
    db.with_connection(|conn| {
        let changed = conn.execute(
            "UPDATE sessions SET is_favorite = ?2 WHERE id = ?1",
            params![session_id, if favorite { 1_i64 } else { 0_i64 }],
        )?;
        if changed == 0 {
            return Err(AppError::InvalidInput(format!("会话不存在或尚未建立索引：{session_id}")));
        }
        Ok(())
    })
}

/// Saves the tags of a session (sanitized).
pub fn set_tags(db: &Database, session_id: &str, tags: Vec<String>) -> Result<(), AppError> {
    let clean = sanitize_tags(tags);
    let json = serde_json::to_string(&clean)?;
    db.with_connection(|conn| {
        let changed = conn.execute(
            "UPDATE sessions SET tags_json = ?2 WHERE id = ?1",
            params![session_id, json],
        )?;
        if changed == 0 {
            return Err(AppError::InvalidInput(format!("会话不存在或尚未建立索引：{session_id}")));
        }
        Ok(())
    })
}

struct SessionRow {
    agent_id: Option<String>,
    workspace_id: Option<String>,
}

fn load_session_row(conn: &Connection, session_id: &str) -> Result<SessionRow, AppError> {
    conn.query_row(
        "SELECT agent_id, workspace_id FROM sessions WHERE id = ?1",
        params![session_id],
        |row| {
            Ok(SessionRow {
                agent_id: row.get(0)?,
                workspace_id: row.get(1)?,
            })
        },
    )
    .map_err(|_| AppError::InvalidInput(format!("会话不存在或尚未建立索引：{session_id}")))
}

fn insert_history(
    conn: &Connection,
    session_id: &str,
    action: &str,
    previous_agent_id: Option<&str>,
    new_agent_id: Option<&str>,
    previous_workspace_id: Option<&str>,
    new_workspace_id: Option<&str>,
    evidence: &str,
) -> Result<(), AppError> {
    let now = now_iso8601();
    let evidence_json = serde_json::to_string(&vec![evidence.to_string()])?;
    conn.execute(
        "INSERT INTO session_attribution_history
            (session_id, actor, action, previous_agent_id, new_agent_id, previous_workspace_id, new_workspace_id, evidence_json, created_at)
         VALUES (?1, 'user', ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            session_id,
            action,
            previous_agent_id,
            new_agent_id,
            previous_workspace_id,
            new_workspace_id,
            evidence_json,
            now
        ],
    )?;
    Ok(())
}

/// Manually attributes a session to an agent (and optionally a workspace).
pub fn assign_to_agent(db: &Database, request: &AssignRequest) -> Result<(), AppError> {
    let evidence = request.evidence.trim();
    if evidence.is_empty() {
        return Err(AppError::InvalidInput("必须填写关联依据".to_string()));
    }
    if request.agent_id.trim().is_empty() {
        return Err(AppError::InvalidInput("缺少目标 Agent".to_string()));
    }
    db.with_connection(|conn| {
        let row = load_session_row(conn, &request.session_id)?;
        let agent_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM agents WHERE id = ?1",
            params![request.agent_id],
            |row| row.get(0),
        )?;
        if agent_exists == 0 {
            return Err(AppError::InvalidInput(format!("目标 Agent 不存在：{}", request.agent_id)));
        }
        let mut new_workspace_id = row.workspace_id.clone();
        if let Some(workspace_id) = &request.workspace_id {
            let workspace_exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
                params![workspace_id],
                |row| row.get(0),
            )?;
            if workspace_exists == 0 {
                return Err(AppError::InvalidInput(format!("目标工作空间不存在：{workspace_id}")));
            }
            new_workspace_id = Some(workspace_id.clone());
        }

        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE sessions SET agent_id = ?2, attribution = 'attributed', attribution_source = 'manual',
                attribution_confidence = 1.0, workspace_id = ?3,
                workspace_source = CASE WHEN ?4 = 1 THEN 'manual' ELSE workspace_source END
             WHERE id = ?1",
            params![
                request.session_id,
                request.agent_id,
                new_workspace_id,
                if request.workspace_id.is_some() { 1_i64 } else { 0_i64 }
            ],
        )?;
        let action = match &row.agent_id {
            None => "assigned",
            Some(previous) if previous == &request.agent_id => "assigned",
            Some(_) => "reassigned",
        };
        insert_history(
            &tx,
            &request.session_id,
            action,
            row.agent_id.as_deref(),
            Some(&request.agent_id),
            row.workspace_id.as_deref(),
            new_workspace_id.as_deref(),
            evidence,
        )?;
        tx.commit()?;
        Ok(())
    })
}

/// Manually links a session to an existing workspace.
pub fn link_workspace(db: &Database, request: &LinkWorkspaceRequest) -> Result<(), AppError> {
    let evidence = request.evidence.trim();
    if evidence.is_empty() {
        return Err(AppError::InvalidInput("必须填写关联依据".to_string()));
    }
    db.with_connection(|conn| {
        let row = load_session_row(conn, &request.session_id)?;
        let workspace_exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM workspaces WHERE id = ?1",
            params![request.workspace_id],
            |row| row.get(0),
        )?;
        if workspace_exists == 0 {
            return Err(AppError::InvalidInput(format!("目标工作空间不存在：{}", request.workspace_id)));
        }
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE sessions SET workspace_id = ?2, workspace_source = 'manual' WHERE id = ?1",
            params![request.session_id, request.workspace_id],
        )?;
        insert_history(
            &tx,
            &request.session_id,
            "workspace_linked",
            row.agent_id.as_deref(),
            row.agent_id.as_deref(),
            row.workspace_id.as_deref(),
            Some(&request.workspace_id),
            evidence,
        )?;
        tx.commit()?;
        Ok(())
    })
}

/// Reads the attribution change history of one session.
pub fn history(db: &Database, session_id: &str) -> Result<Vec<AttributionHistoryEntry>, AppError> {
    db.with_connection(|conn| {
        let mut statement = conn.prepare(
            "SELECT id, session_id, created_at, actor, action, previous_agent_id, new_agent_id,
                    previous_workspace_id, new_workspace_id, evidence_json
             FROM session_attribution_history WHERE session_id = ?1 ORDER BY created_at ASC, id ASC",
        )?;
        let rows = statement.query_map(params![session_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, String>(9)?,
            ))
        })?;
        let mut entries = Vec::new();
        for row in rows {
            let (
                id,
                session_id,
                timestamp,
                actor,
                action,
                previous_agent_id,
                new_agent_id,
                previous_workspace_id,
                new_workspace_id,
                evidence_json,
            ) = row?;
            let evidence: Vec<String> = serde_json::from_str::<Value>(&evidence_json)
                .ok()
                .and_then(|value| {
                    value
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|item| item.as_str().map(str::to_string))
                                .collect()
                        })
                        .or_else(|| value.as_str().map(|text| vec![text.to_string()]))
                })
                .unwrap_or_default();
            entries.push(AttributionHistoryEntry {
                id: format!("hist-{id}"),
                session_id,
                timestamp,
                actor,
                action,
                previous_agent_id,
                new_agent_id,
                previous_workspace_id,
                new_workspace_id,
                evidence,
            });
        }
        Ok(entries)
    })
}

// Keep imported items used in this module even when features change.
#[allow(dead_code)]
fn _type_anchors(_instance: &InstanceInfo, _session: &SessionInfo) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::domain::SessionStatus;
    use crate::services::scan::{BaseScan, WorkspaceSeed};
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-snapshot-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn make_session(id: &str, agent_id: Option<&str>, workspace_id: Option<&str>, cwd: Option<&str>) -> SessionInfo {
        let attributed = agent_id.is_some();
        SessionInfo {
            id: id.to_string(),
            source_session_id: Some(id.to_string()),
            agent_id: agent_id.map(str::to_string),
            instance_id: None,
            workspace_id: workspace_id.map(str::to_string),
            title: format!("会话 {id}"),
            source_format: "codex-rollout-jsonl".to_string(),
            source_path: Some(format!("C:\\logs\\{id}.jsonl")),
            source_status: SessionSourceStatus::Available,
            source_status_reason: String::new(),
            content_support: SessionContentSupport::Supported,
            last_message_preview: Some("最后一条消息".to_string()),
            started_at: "2026-06-10T08:00:00.000Z".to_string(),
            last_activity_at: "2026-06-10T08:05:00.000Z".to_string(),
            message_count: 2,
            token_count: Some(100),
            tags: Vec::new(),
            is_favorite: false,
            status: SessionStatus::Active,
            attribution: if attributed {
                SessionAttribution::Attributed
            } else {
                SessionAttribution::Unassigned
            },
            attribution_source: if attributed {
                AttributionSource::Adapter
            } else {
                AttributionSource::Unknown
            },
            attribution_confidence: if attributed { 1.0 } else { 0.0 },
            attribution_evidence: if attributed {
                vec!["由 Codex 适配器只读解析".to_string()]
            } else {
                vec!["来源文件缺少 Agent 标识".to_string()]
            },
            workspace_source: if workspace_id.is_some() {
                WorkspaceLinkSource::Metadata
            } else {
                WorkspaceLinkSource::Unknown
            },
            recognition_status: if attributed {
                SessionRecognitionStatus::Recognized
            } else {
                SessionRecognitionStatus::UnsupportedFormat
            },
            recognition_reason: if attributed {
                String::new()
            } else {
                "来源格式无法识别".to_string()
            },
            messages: Vec::new(),
            workspace_cwd: cwd.map(str::to_string),
        }
    }

    fn base_scan() -> BaseScan {
        BaseScan {
            scanned_at: "2026-06-10T12:00:00.000Z".to_string(),
            sessions: vec![
                make_session("codex:s1", Some("codex"), Some("ws-1"), Some("C:\\Work\\Demo")),
                make_session("unassigned:u1", None, None, None),
            ],
            instances: vec![InstanceInfo {
                instance_id: "codex-4242-1000".to_string(),
                agent_id: "codex".to_string(),
                pid: 4242,
                started_at: "2026-06-10T09:00:00.000Z".to_string(),
                ended_at: None,
                is_foreground: true,
                executable_path: Some("C:\\fake\\codex.exe".to_string()),
                window_title: Some("Codex".to_string()),
                state: AgentActivityState::Foreground,
                state_reason: "检测到正在前台运行的进程".to_string(),
                last_activity_at: Some("2026-06-10T09:00:00.000Z".to_string()),
            }],
            adapters: Vec::new(),
            workspaces: vec![WorkspaceSeed {
                id: "ws-1".to_string(),
                name: "Demo".to_string(),
                path: "C:\\Work\\Demo".to_string(),
                path_accessible: true,
            }],
            logos: Default::default(),
            installed: Vec::new(),
            artifacts: Vec::new(),
        }
    }

    fn open_db(dir: &std::path::Path) -> Database {
        let database = Database::open(&dir.join("app.db")).expect("open db");
        ensure_default_rules(&database).expect("seed rules");
        database
    }

    #[test]
    fn compose_builds_agents_workspaces_relations_and_keeps_unassigned() {
        let dir = temp_dir("compose");
        let database = open_db(&dir);
        let snapshot = compose(&database, &base_scan()).expect("compose");

        assert_eq!(snapshot.agents.len(), 1);
        let agent = &snapshot.agents[0];
        assert_eq!(agent.id, "codex");
        assert_eq!(agent.session_count, 1);
        assert_eq!(agent.workspace_count, 1);
        assert_eq!(agent.activity_state, AgentActivityState::Foreground);
        assert_eq!(agent.instances.len(), 1);

        assert_eq!(snapshot.workspaces.len(), 1);
        assert_eq!(snapshot.workspaces[0].session_count, 1);
        assert_eq!(snapshot.workspaces[0].agent_ids, vec!["codex".to_string()]);

        assert_eq!(snapshot.relations.len(), 2);
        assert!(snapshot.relations.iter().any(|relation| relation.relation_type == "agent_session"));
        assert!(snapshot.relations.iter().any(|relation| relation.relation_type == "session_workspace"));
        assert!(snapshot.relations.iter().all(|relation| !relation.evidence.is_empty()));

        let unassigned = snapshot
            .sessions
            .iter()
            .find(|session| session.id == "unassigned:u1")
            .expect("unassigned session present");
        assert_eq!(unassigned.attribution, SessionAttribution::Unassigned);
        assert!(unassigned.agent_id.is_none());

        assert_eq!(snapshot.protection_rules.len(), DEFAULT_RULES.len());
        assert!(snapshot.activity.iter().any(|event| event.session_id.as_deref() == Some("codex:s1")));

        // Idempotent sync: composing again does not fail or duplicate.
        let again = compose(&database, &base_scan()).expect("compose again");
        assert_eq!(again.agents.len(), 1);
        assert_eq!(again.sessions.len(), 2);

        dir_cleanup(&dir);
    }

    #[test]
    fn overrides_and_manual_links_persist_across_recompose() {
        let dir = temp_dir("overrides");
        let database = open_db(&dir);
        compose(&database, &base_scan()).expect("initial compose");

        set_favorite(&database, "codex:s1", true).expect("favorite");
        set_tags(&database, "codex:s1", vec![" x ".into(), "x".into(), "y".into(), "".into()]).expect("tags");
        assign_to_agent(
            &database,
            &AssignRequest {
                session_id: "unassigned:u1".to_string(),
                agent_id: "codex".to_string(),
                workspace_id: Some("ws-1".to_string()),
                evidence: "用户确认：该会话属于 Codex".to_string(),
            },
        )
        .expect("assign");
        link_workspace(
            &database,
            &LinkWorkspaceRequest {
                session_id: "codex:s1".to_string(),
                workspace_id: "ws-1".to_string(),
                evidence: "用户确认：工作目录为 Demo".to_string(),
            },
        )
        .expect("link workspace");

        let snapshot = compose(&database, &base_scan()).expect("compose with overrides");

        let s1 = snapshot.sessions.iter().find(|s| s.id == "codex:s1").unwrap();
        assert!(s1.is_favorite);
        assert_eq!(s1.tags, vec!["x".to_string(), "y".to_string()]);
        assert_eq!(s1.workspace_source, WorkspaceLinkSource::Manual);

        let u1 = snapshot.sessions.iter().find(|s| s.id == "unassigned:u1").unwrap();
        assert_eq!(u1.attribution, SessionAttribution::Attributed);
        assert_eq!(u1.attribution_source, AttributionSource::Manual);
        assert_eq!(u1.agent_id.as_deref(), Some("codex"));
        assert_eq!(u1.workspace_id.as_deref(), Some("ws-1"));
        assert_eq!(u1.workspace_source, WorkspaceLinkSource::Manual);
        assert_eq!(u1.attribution_evidence, vec!["用户确认：该会话属于 Codex".to_string()]);

        // The agent now owns both sessions after manual attribution.
        let agent = snapshot.agents.iter().find(|a| a.id == "codex").unwrap();
        assert_eq!(agent.session_count, 2);

        let history_u1 = history(&database, "unassigned:u1").expect("history u1");
        assert_eq!(history_u1.len(), 1);
        assert_eq!(history_u1[0].actor, "user");
        assert_eq!(history_u1[0].action, "assigned");
        assert_eq!(history_u1[0].new_agent_id.as_deref(), Some("codex"));
        assert_eq!(history_u1[0].evidence, vec!["用户确认：该会话属于 Codex".to_string()]);

        let history_s1 = history(&database, "codex:s1").expect("history s1");
        assert_eq!(history_s1.len(), 1);
        assert_eq!(history_s1[0].action, "workspace_linked");
        assert_eq!(history_s1[0].new_workspace_id.as_deref(), Some("ws-1"));

        // Re-running the scan (same base) must not overwrite the overrides.
        let after_rescan = compose(&database, &base_scan()).expect("compose after rescan");
        let u1_again = after_rescan.sessions.iter().find(|s| s.id == "unassigned:u1").unwrap();
        assert_eq!(u1_again.agent_id.as_deref(), Some("codex"));
        assert_eq!(u1_again.attribution_source, AttributionSource::Manual);
        let s1_again = after_rescan.sessions.iter().find(|s| s.id == "codex:s1").unwrap();
        assert!(s1_again.is_favorite);

        dir_cleanup(&dir);
    }

    #[test]
    fn rejects_invalid_manual_operations() {
        let dir = temp_dir("reject");
        let database = open_db(&dir);
        compose(&database, &base_scan()).expect("compose");

        let empty_evidence = assign_to_agent(
            &database,
            &AssignRequest {
                session_id: "unassigned:u1".to_string(),
                agent_id: "codex".to_string(),
                workspace_id: None,
                evidence: "   ".to_string(),
            },
        );
        assert!(matches!(empty_evidence, Err(AppError::InvalidInput(_))));

        let unknown_agent = assign_to_agent(
            &database,
            &AssignRequest {
                session_id: "unassigned:u1".to_string(),
                agent_id: "missing-agent".to_string(),
                workspace_id: None,
                evidence: "依据".to_string(),
            },
        );
        assert!(matches!(unknown_agent, Err(AppError::InvalidInput(_))));

        let unknown_workspace = link_workspace(
            &database,
            &LinkWorkspaceRequest {
                session_id: "codex:s1".to_string(),
                workspace_id: "ws-missing".to_string(),
                evidence: "依据".to_string(),
            },
        );
        assert!(matches!(unknown_workspace, Err(AppError::InvalidInput(_))));

        let unknown_session = set_favorite(&database, "missing-session", true);
        assert!(matches!(unknown_session, Err(AppError::InvalidInput(_))));

        // Nothing was changed by the rejected operations.
        let snapshot = compose(&database, &base_scan()).expect("compose after rejects");
        let u1 = snapshot.sessions.iter().find(|s| s.id == "unassigned:u1").unwrap();
        assert_eq!(u1.attribution, SessionAttribution::Unassigned);

        dir_cleanup(&dir);
    }

    #[test]
    fn default_rules_are_seeded_once() {
        let dir = temp_dir("rules");
        let database = open_db(&dir);
        ensure_default_rules(&database).expect("second seed is a no-op");
        let rules = database
            .with_connection(|conn| load_rules(conn))
            .expect("load rules");
        assert_eq!(rules.len(), DEFAULT_RULES.len());
        assert!(rules.iter().all(|rule| rule.enabled));
        dir_cleanup(&dir);
    }

    fn dir_cleanup(dir: &std::path::Path) {
        let _ = std::fs::remove_dir_all(dir);
    }
}
