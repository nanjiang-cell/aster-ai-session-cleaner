//! User-registered custom AI clients. These appear in the Agent list with
//! their own icon and live running state; their registered data folder is
//! scanned read-only for session files (`.jsonl` / `.json` / `.txt` / `.md`)
//! with a best-effort generic parser.

use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::errors::AppError;
use crate::models::domain::{
    AgentActivityState, SessionAttribution, SessionContentSupport, SessionRecognitionStatus,
    SessionSourceStatus, WorkspaceLinkSource,
};
use crate::models::environment::{
    AgentInfo, EnvironmentSnapshot, InstanceInfo, MessageInfo, SessionInfo,
};
use crate::services::scan::generic::parse_transcript;
use crate::services::scan::{self, WorkspaceSeed};
use crate::services::AppState;
use crate::utils::checksum::fnv1a64_hex;
use crate::utils::time::now_iso8601;

const MAX_CUSTOM_FILES: usize = 200;
const MAX_CUSTOM_DEPTH: usize = 3;
const MAX_CUSTOM_FILE_BYTES: u64 = 30 * 1024 * 1024;
const MAX_CUSTOM_MESSAGES: usize = 40;

/// Sessions + workspaces discovered in registered custom data folders.
pub struct CustomScanResult {
    pub sessions: Vec<SessionInfo>,
    pub workspaces: Vec<WorkspaceSeed>,
}

fn is_custom_transcript(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "jsonl" | "ndjson" | "json" | "txt" | "md" | "log")
}

fn skip_dir(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "node_modules" | ".git" | "target" | "cache" | "temp" | "tmp" | "sandbox_trash" | "logs"
    )
}

fn collect_custom_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > MAX_CUSTOM_DEPTH || out.len() >= MAX_CUSTOM_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut subdirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !skip_dir(&entry.file_name().to_string_lossy()) {
                subdirs.push(path);
            }
            continue;
        }
        if path.is_symlink() || !is_custom_transcript(&path) {
            continue;
        }
        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        if size == 0 || size > MAX_CUSTOM_FILE_BYTES {
            continue;
        }
        files.push(path);
    }
    files.sort();
    subdirs.sort();
    for file in files {
        if out.len() >= MAX_CUSTOM_FILES {
            break;
        }
        out.push(file);
    }
    for subdir in subdirs {
        if out.len() >= MAX_CUSTOM_FILES {
            break;
        }
        collect_custom_files(&subdir, out, depth + 1);
    }
}

fn file_mtime_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as i64,
    )
}

/// Read-only scan of every registered custom client's data directory.
pub fn scan_custom_sessions(agents: &[CustomAgentInfo]) -> CustomScanResult {
    let mut sessions: Vec<SessionInfo> = Vec::new();
    let mut workspaces: Vec<WorkspaceSeed> = Vec::new();
    for agent in agents {
        let Some(data_dir) = agent
            .data_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
        else {
            continue;
        };
        let root = Path::new(data_dir);
        if !root.is_dir() {
            continue;
        }
        let normalized_root = data_dir.trim_end_matches(['\\', '/']).to_string();
        let workspace_id = scan::workspace_id_for(&normalized_root);
        if !workspaces.iter().any(|ws| ws.id == workspace_id) {
            workspaces.push(WorkspaceSeed {
                id: workspace_id.clone(),
                name: scan::workspace_name(&normalized_root),
                path: normalized_root.clone(),
                path_accessible: true,
            });
        }
        let agent_id = format!("custom:{}", agent.id);
        let mut files: Vec<PathBuf> = Vec::new();
        collect_custom_files(root, &mut files, 0);
        for file in &files {
            if let Some(session) =
                build_custom_session(&agent_id, &agent.name, root, file, &workspace_id, &normalized_root)
            {
                sessions.push(session);
            }
        }
    }
    CustomScanResult {
        sessions,
        workspaces,
    }
}

fn build_custom_session(
    agent_id: &str,
    agent_name: &str,
    root: &Path,
    file: &Path,
    workspace_id: &str,
    workspace_path: &str,
) -> Option<SessionInfo> {
    let file_text = file.to_string_lossy().to_string();
    let relative = file
        .strip_prefix(root)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| file.to_string_lossy().to_string());
    let mtime = file_mtime_ms(file).unwrap_or_else(scan::now_ms);
    let parsed = parse_transcript(file);
    let total_count = parsed.len() as i64;

    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut first_user_text: Option<String> = None;
    let mut last_preview: Option<String> = None;
    let mut started_ms: Option<i64> = None;
    let mut last_ms: Option<i64> = None;
    for message in parsed.into_iter().take(MAX_CUSTOM_MESSAGES) {
        let ts = message.timestamp_ms.unwrap_or(mtime);
        started_ms = Some(started_ms.map_or(ts, |current| current.min(ts)));
        last_ms = Some(last_ms.map_or(ts, |current| current.max(ts)));
        if message.role == "user" && first_user_text.is_none() {
            first_user_text = Some(scan::excerpt(&message.text, 40));
        }
        last_preview = Some(message.text.clone());
        messages.push(MessageInfo {
            id: format!("msg-{}", messages.len() + 1),
            sequence: messages.len() as i64 + 1,
            role: message.role,
            created_at: scan::ms_to_iso(ts),
            excerpt: message.text,
            token_count: None,
        });
    }

    let started = started_ms.unwrap_or(mtime);
    let last = last_ms.unwrap_or(mtime);
    let stem = file
        .file_stem()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let generic_stem = stem.is_empty()
        || stem.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_')
        || matches!(stem.to_lowercase().as_str(), "chat" | "messages" | "session" | "history" | "conversation" | "data");
    let title = first_user_text.unwrap_or_else(|| {
        if generic_stem {
            format!("{agent_name} · {relative}")
        } else {
            stem.clone()
        }
    });

    let hash = &fnv1a64_hex(format!("{agent_id}::{relative}").as_bytes())[..12];
    let mut session = SessionInfo {
        id: format!("custom-{hash}"),
        source_session_id: Some(relative.clone()),
        agent_id: Some(agent_id.to_string()),
        instance_id: None,
        workspace_id: Some(workspace_id.to_string()),
        title,
        source_format: "custom-file".to_string(),
        source_path: Some(file_text.clone()),
        source_status: SessionSourceStatus::Available,
        source_status_reason: String::new(),
        content_support: SessionContentSupport::Supported,
        last_message_preview: last_preview,
        started_at: scan::ms_to_iso(started),
        last_activity_at: scan::ms_to_iso(last),
        message_count: total_count,
        token_count: None,
        tags: Vec::new(),
        is_favorite: false,
        status: scan::status_for(last, scan::now_ms()),
        attribution: SessionAttribution::Attributed,
        attribution_source: crate::models::domain::AttributionSource::Adapter,
        attribution_confidence: 0.8,
        attribution_evidence: Vec::new(),
        workspace_source: WorkspaceLinkSource::Metadata,
        recognition_status: SessionRecognitionStatus::Recognized,
        recognition_reason: String::new(),
        messages,
        workspace_cwd: Some(workspace_path.to_string()),
    };
    let mut evidence = vec![
        format!("已登记的自定义 AI 数据目录：{workspace_path}"),
        format!("会话文件：{}", file.display()),
    ];
    if total_count == 0 {
        evidence.push("未从文件中识别出对话消息（仅保留文件索引）".to_string());
    }
    scan::mark_attributed(&mut session, &format!("自定义 AI（{agent_name}）"), evidence);
    session.attribution_confidence = 0.8;
    if total_count == 0 {
        session.content_support = SessionContentSupport::Unavailable;
        session.source_status_reason = "未能从该文件中识别出对话消息。".to_string();
    }
    Some(session)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomAgentInfo {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub executable_path: Option<String>,
    pub data_dir: Option<String>,
    pub icon_path: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CustomAgentInput {
    pub name: String,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub executable_path: Option<String>,
    #[serde(default)]
    pub data_dir: Option<String>,
    #[serde(default)]
    pub icon_path: Option<String>,
}

fn non_empty(value: Option<&String>) -> Option<String> {
    value.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

impl AppState {
    pub fn custom_agents(&self) -> Result<Vec<CustomAgentInfo>, AppError> {
        self.database.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, name, vendor, executable_path, data_dir, icon_path, created_at FROM custom_agents ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(CustomAgentInfo {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    vendor: row.get(2)?,
                    executable_path: row.get(3)?,
                    data_dir: row.get(4)?,
                    icon_path: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?;
            let mut list = Vec::new();
            for row in rows {
                list.push(row?);
            }
            Ok(list)
        })
    }

    pub fn add_custom_agent(&self, input: &CustomAgentInput) -> Result<Vec<CustomAgentInfo>, AppError> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::InvalidInput("请填写名称".to_string()));
        }
        let executable = non_empty(input.executable_path.as_ref());
        let data_dir = non_empty(input.data_dir.as_ref());
        let icon = non_empty(input.icon_path.as_ref());
        if executable.is_none() && data_dir.is_none() {
            return Err(AppError::InvalidInput("请至少填写程序路径或数据目录之一".to_string()));
        }
        if let Some(exe) = &executable {
            if !Path::new(exe).is_file() {
                return Err(AppError::InvalidInput(format!("程序路径不存在：{exe}")));
            }
        }
        if let Some(dir) = &data_dir {
            if !Path::new(dir).is_dir() {
                return Err(AppError::InvalidInput(format!("数据目录不存在：{dir}")));
            }
        }
        if let Some(icon_path) = &icon {
            if !Path::new(icon_path).is_file() {
                return Err(AppError::InvalidInput(format!("图标文件不存在：{icon_path}")));
            }
        }
        let vendor = non_empty(input.vendor.as_ref()).unwrap_or_else(|| "自定义".to_string());
        let id = format!("c-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let now = now_iso8601();
        self.database.with_connection(|conn| {
            conn.execute(
                "INSERT INTO custom_agents (id, name, vendor, executable_path, data_dir, icon_path, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![id, name, vendor, executable, data_dir, icon, now],
            )?;
            Ok(())
        })?;
        *self.scan.lock().map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))? = None;
        self.custom_agents()
    }

    pub fn remove_custom_agent(&self, id: &str) -> Result<Vec<CustomAgentInfo>, AppError> {
        self.database.with_connection(|conn| {
            conn.execute("DELETE FROM custom_agents WHERE id = ?1", params![id])?;
            Ok(())
        })?;
        *self.scan.lock().map_err(|_| AppError::Internal("扫描缓存锁已失效".to_string()))? = None;
        Ok(self.custom_agents()?)
    }

    /// Adds registered custom clients to a composed snapshot: own icon, live
    /// running state (by executable name) and session counts from the
    /// read-only scan of their registered data folders.
    pub(crate) fn apply_custom_agents(&self, snapshot: &mut EnvironmentSnapshot) -> Result<(), AppError> {
        let custom = self.custom_agents()?;
        if custom.is_empty() {
            return Ok(());
        }
        let processes = scan::processes::scan();
        for entry in &custom {
            let agent_id = format!("custom:{}", entry.id);
            let exe_name = entry
                .executable_path
                .as_deref()
                .and_then(|path| Path::new(path).file_name())
                .map(|name| name.to_string_lossy().to_lowercase());
            let mut instances: Vec<InstanceInfo> = Vec::new();
            if let Some(exe_name) = &exe_name {
                for process in processes.iter().filter(|p| p.name.to_lowercase() == *exe_name) {
                    let started_at = process
                        .started_at_ms
                        .map(|ms| crate::services::scan::ms_to_iso(ms))
                        .unwrap_or_else(now_iso8601);
                    instances.push(InstanceInfo {
                        instance_id: format!("{agent_id}-{}-{}", process.pid, started_at),
                        agent_id: agent_id.clone(),
                        pid: process.pid,
                        started_at: started_at.clone(),
                        ended_at: None,
                        is_foreground: process.is_foreground,
                        executable_path: process.exe_path.clone().or_else(|| entry.executable_path.clone()),
                        window_title: process.window_title.clone(),
                        state: if process.is_foreground {
                            AgentActivityState::Foreground
                        } else {
                            AgentActivityState::Background
                        },
                        state_reason: if process.is_foreground {
                            "检测到运行中的进程，且窗口位于前台".to_string()
                        } else {
                            "检测到运行中的进程（后台窗口）".to_string()
                        },
                        last_activity_at: Some(started_at),
                    });
                }
            }
            let exe_missing = entry
                .executable_path
                .as_deref()
                .map(|path| !Path::new(path).is_file())
                .unwrap_or(false);
            let data_missing = entry
                .data_dir
                .as_deref()
                .map(|path| !Path::new(path).is_dir())
                .unwrap_or(false);
            let (state, reason) = if exe_missing || data_missing {
                (
                    AgentActivityState::Unknown,
                    if exe_missing {
                        "已登记，但当前电脑未找到该程序路径（换机后需重新登记）".to_string()
                    } else {
                        "已登记，但当前电脑未找到该数据目录（换机后需重新登记）".to_string()
                    },
                )
            } else if instances.is_empty() {
                (
                    AgentActivityState::Exited,
                    if exe_name.is_some() {
                        "已登记，当前未检测到运行中的进程".to_string()
                    } else {
                        "已登记（未填写程序路径，无法检测运行状态）".to_string()
                    },
                )
            } else {
                (
                    AgentActivityState::Background,
                    format!("检测到 {} 个运行实例（自定义 AI）", instances.len()),
                )
            };
            let last_activity = instances.iter().filter_map(|i| i.last_activity_at.clone()).max();
            let custom_sessions: Vec<&SessionInfo> = snapshot
                .sessions
                .iter()
                .filter(|session| session.agent_id.as_deref() == Some(agent_id.as_str()))
                .collect();
            let session_count = custom_sessions.len();
            let mut workspace_ids: Vec<String> = Vec::new();
            for session in &custom_sessions {
                if let Some(ws) = &session.workspace_id {
                    if !workspace_ids.contains(ws) {
                        workspace_ids.push(ws.clone());
                    }
                }
            }
            let mut last_activity = last_activity;
            for session in &custom_sessions {
                last_activity = Some(match last_activity {
                    Some(current) => current.max(session.last_activity_at.clone()),
                    None => session.last_activity_at.clone(),
                });
            }
            let artifact_count = snapshot
                .artifacts
                .iter()
                .filter(|artifact| artifact.agent_id.as_deref() == Some(agent_id.as_str()))
                .count();
            let description = match &entry.data_dir {
                Some(dir) if session_count > 0 => format!(
                    "自定义 AI（已登记）：{dir}。已只读解析数据目录中的 {session_count} 个会话文件，不会自动删除任何文件。"
                ),
                Some(dir) => format!(
                    "自定义 AI（已登记）：{dir}。数据目录中暂未发现可解析的会话文件（支持 .jsonl / .json / .txt / .md）。"
                ),
                None => "自定义 AI（已登记）：未填写数据目录，仅展示运行状态与图标；不会自动删除任何文件。".to_string(),
            };
            snapshot.agents.push(AgentInfo {
                id: agent_id.clone(),
                name: entry.name.clone(),
                vendor: entry.vendor.clone(),
                icon_key: "chat".to_string(),
                adapter_id: Some("custom".to_string()),
                executable_path: entry.executable_path.clone(),
                description,
                instances,
                activity_state: state,
                state_reason: reason,
                last_activity_at: last_activity,
                session_count,
                workspace_count: workspace_ids.len(),
                artifact_count,
                workspace_ids,
            });
            // Own icon: user-provided .ico/.png file, otherwise from the exe.
            let icon_bytes: Option<(Vec<u8>, &str)> = entry
                .icon_path
                .as_deref()
                .and_then(|path| {
                    std::fs::read(path).ok().map(|bytes| {
                        let mime = if path.to_lowercase().ends_with(".png") { "image/png" } else { "image/x-icon" };
                        (bytes, mime)
                    })
                })
                .or_else(|| entry.executable_path.as_deref().and_then(|exe| scan::logos::extract_icon(Path::new(exe)).map(|bytes| (bytes, "image/x-icon"))));
            if let Some((bytes, mime)) = icon_bytes {
                snapshot.logos.insert(agent_id, format!("data:{mime};base64,{}", scan::logos::base64_encode(&bytes)));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn scans_registered_data_dir_read_only() {
        let dir = std::env::temp_dir().join(format!("aster-custom-{}", uuid::Uuid::new_v4()));
        let nested = dir.join("chats");
        fs::create_dir_all(&nested).expect("mkdir");
        fs::write(
            nested.join("session-01.jsonl"),
            "{\"role\":\"user\",\"content\":\"帮我重构这个模块\",\"timestamp\":\"2026-12-22T08:00:00Z\"}\n{\"role\":\"assistant\",\"content\":\"好的，先看目录结构。\"}\n",
        )
        .expect("write transcript");
        // Non-transcript files are ignored.
        fs::write(nested.join("image.png"), [0u8, 1, 2, 3]).expect("write png");

        let agent = CustomAgentInfo {
            id: "c-test".to_string(),
            name: "测试客户端".to_string(),
            vendor: "自定义".to_string(),
            executable_path: None,
            data_dir: Some(dir.to_string_lossy().to_string()),
            icon_path: None,
            created_at: "2026-12-26T00:00:00.000Z".to_string(),
        };
        let result = scan_custom_sessions(std::slice::from_ref(&agent));
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.agent_id.as_deref(), Some("custom:c-test"));
        assert_eq!(session.source_format, "custom-file");
        assert_eq!(session.title, "帮我重构这个模块");
        assert_eq!(session.message_count, 2);
        assert_eq!(session.messages.len(), 2);
        assert_eq!(session.attribution_confidence, 0.8);
        assert!(session.source_path.as_deref().unwrap().ends_with("session-01.jsonl"));
        assert!(session.source_path.as_deref().unwrap().contains("chats"));
        assert_eq!(result.workspaces.len(), 1);
        assert_eq!(result.workspaces[0].id, session.workspace_id.clone().unwrap());
        assert!(session.messages[0].created_at.starts_with("2026-12-22T08:00:00"));

        // The source file is still untouched (read-only scan).
        assert!(nested.join("session-01.jsonl").is_file());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn agent_without_data_dir_yields_nothing() {
        let agent = CustomAgentInfo {
            id: "c-empty".to_string(),
            name: "无目录".to_string(),
            vendor: "自定义".to_string(),
            executable_path: None,
            data_dir: None,
            icon_path: None,
            created_at: "2026-12-26T00:00:00.000Z".to_string(),
        };
        let result = scan_custom_sessions(std::slice::from_ref(&agent));
        assert!(result.sessions.is_empty());
        assert!(result.workspaces.is_empty());
    }
}
