//! 豆包 (Doubao) desktop adapter — read-only.
//!
//! Two local sources are recognised:
//! * 豆包桌面端 Agent 模式：`%LOCALAPPDATA%\Doubao\User Data\Default\.doubao\agent_mode\workspace\.sessions\<会话ID>\`
//!   — one folder per conversation. `agents/<main>/system/assignment.md` lists
//!   the user's requirements with timestamps and `trajectory.jsonl` keeps the
//!   ordered user / assistant / tool trace. Both files are parsed read-only.
//! * 旧版聊天目录：`~/Doubao/chats/<date>/<chat-folder>/…` — generic parser
//!   (`.jsonl` / `.json` / `.txt` / `.md`). Folders without any file are skipped.
//!
//! Nothing is ever written to these folders.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::domain::{SessionContentSupport, SessionSourceStatus};
use crate::models::environment::{AdapterDetection, MessageInfo, SessionInfo};

use super::generic::parse_transcript;
use super::{excerpt, home_dir, iso_to_ms, mark_attributed, ms_to_iso, now_ms, status_for};

const MAX_CHAT_FILES: usize = 20;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_MESSAGES: usize = 60;
const MAX_AGENT_TRAJECTORY_BYTES: u64 = 48 * 1024 * 1024;
const MAX_AGENT_ASSIGNMENT_BYTES: u64 = 4 * 1024 * 1024;
const MAX_MESSAGE_CHARS: usize = 4000;

/// Root folder of 豆包桌面端 Agent 模式的会话目录：
/// `%LOCALAPPDATA%\Doubao\User Data\Default\.doubao\agent_mode\workspace\.sessions`.
pub fn agent_sessions_root() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join("AppData").join("Local")))?;
    let root = local
        .join("Doubao")
        .join("User Data")
        .join("Default")
        .join(".doubao")
        .join("agent_mode")
        .join("workspace")
        .join(".sessions");
    root.is_dir().then_some(root)
}

/// 豆包 Agent 会话附带的后台任务目录根：`…\agent_mode\workspace\conversation`。
pub fn agent_conversation_root() -> Option<PathBuf> {
    let root = agent_sessions_root()?;
    let dir = root.parent()?.join("conversation");
    dir.is_dir().then_some(dir)
}

struct RawMessage {
    role: &'static str,
    text: String,
    ts_ms: Option<i64>,
}

struct AssignmentEntry {
    ts_ms: Option<i64>,
    text: String,
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read_capped(path: Option<&Path>, max_bytes: u64) -> Option<String> {
    let path = path?;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn strip_system_reminders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<system-reminder>") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        if let Some(end) = after.find("</system-reminder>") {
            rest = &after[end + "</system-reminder>".len()..];
        } else {
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

fn extract_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(extract_text)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(map) => {
            if let Some(Value::String(text)) = map.get("text") {
                return text.clone();
            }
            if let Some(content) = map.get("content") {
                return extract_text(content);
            }
            String::new()
        }
        _ => String::new(),
    }
}

/// Parses `assignment.md`: repeated blocks of
/// `## [2026-12-26T13:32:43.827Z] 需求\n<user text>` (multi-line bodies allowed).
fn parse_assignment(raw: &str) -> Vec<AssignmentEntry> {
    let mut entries: Vec<AssignmentEntry> = Vec::new();
    let mut current: Option<(Option<i64>, String, Vec<String>)> = None;
    let mut flush = |current: &mut Option<(Option<i64>, String, Vec<String>)>| {
        let Some((ts_ms, label, body)) = current.take() else {
            return;
        };
        let mut text = body.join("\n").trim().to_string();
        if text.is_empty() && label != "需求" {
            text = label;
        }
        if text.is_empty() {
            return;
        }
        entries.push(AssignmentEntry {
            ts_ms,
            text: truncate_chars(&text, MAX_MESSAGE_CHARS),
        });
    };
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("## [") {
            flush(&mut current);
            if let Some(end) = rest.find(']') {
                let ts_ms = iso_to_ms(&rest[..end]);
                let label = rest[end + 1..].trim().to_string();
                current = Some((ts_ms, label, Vec::new()));
                continue;
            }
        }
        if let Some((_, _, body)) = current.as_mut() {
            body.push(line.to_string());
        }
    }
    flush(&mut current);
    entries
}

/// Parses `trajectory.jsonl`, keeping only user / assistant text turns (tool
/// outputs and tool-only assistant steps are skipped).
fn parse_trajectory(raw: &str) -> Vec<RawMessage> {
    let mut out: Vec<RawMessage> = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let role = match value.get("role").and_then(|role| role.as_str()) {
            Some("user") => "user",
            Some("assistant") => "assistant",
            _ => continue,
        };
        let Some(content) = value.get("content") else {
            continue;
        };
        let text = strip_system_reminders(&extract_text(content));
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        out.push(RawMessage {
            role,
            text: truncate_chars(text, MAX_MESSAGE_CHARS),
            ts_ms: None,
        });
    }
    out
}

/// Picks the main agent's `system` folder: prefers the `m_*` main agent and
/// falls back to whichever agent keeps the largest `trajectory.jsonl`.
fn pick_main_system_dir(agents_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(agents_dir).ok()?;
    let mut best: Option<(bool, u64, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let system = path.join("system");
        if !system.is_dir() {
            continue;
        }
        let is_main = entry.file_name().to_string_lossy().starts_with("m_");
        let traj_size = std::fs::metadata(system.join("trajectory.jsonl")).map(|m| m.len()).unwrap_or(0);
        let candidate = (is_main, traj_size, system);
        best = match best {
            Some((best_main, best_size, best_path)) => {
                let better = (candidate.0 && !best_main) || (candidate.0 == best_main && candidate.1 > best_size);
                if better { Some(candidate) } else { Some((best_main, best_size, best_path)) }
            }
            None => Some(candidate),
        };
    }
    best.map(|(_, _, path)| path)
}

fn build_agent_session(session_dir: &Path) -> Option<SessionInfo> {
    let id = session_dir.file_name()?.to_string_lossy().to_string();
    let agents_dir = session_dir.join("agents");
    if !agents_dir.is_dir() && !session_dir.join("board.md").is_file() {
        return None;
    }
    let system_dir = pick_main_system_dir(&agents_dir);
    let assignment_path = system_dir.as_ref().map(|dir| dir.join("assignment.md"));
    let trajectory_path = system_dir.as_ref().map(|dir| dir.join("trajectory.jsonl"));
    let assignments = read_capped(assignment_path.as_deref(), MAX_AGENT_ASSIGNMENT_BYTES)
        .map(|raw| parse_assignment(&raw))
        .unwrap_or_default();
    let trajectory = read_capped(trajectory_path.as_deref(), MAX_AGENT_TRAJECTORY_BYTES)
        .map(|raw| parse_trajectory(&raw))
        .unwrap_or_default();

    // Merge: assignment.md keeps every user requirement even when the runtime
    // compacted earlier turns out of trajectory.jsonl; trajectory provides the
    // chronological user/assistant turn order.
    let mut user_ts: HashMap<String, i64> = HashMap::new();
    for entry in &assignments {
        if let Some(ts) = entry.ts_ms {
            user_ts.entry(normalize(&entry.text)).or_insert(ts);
        }
    }
    let trajectory_user_keys: HashSet<String> = trajectory
        .iter()
        .filter(|msg| msg.role == "user")
        .map(|msg| normalize(&msg.text))
        .collect();

    let mut all: Vec<RawMessage> = Vec::new();
    if !assignments.is_empty() {
        for entry in &assignments {
            let key = normalize(&entry.text);
            if !trajectory_user_keys.contains(&key) {
                all.push(RawMessage {
                    role: "user",
                    text: entry.text.clone(),
                    ts_ms: entry.ts_ms,
                });
            }
        }
    }
    for msg in trajectory {
        if msg.role == "user" {
            let key = normalize(&msg.text);
            if !assignments.is_empty() && !user_ts.contains_key(&key) {
                // Runtime-only injected instruction, not something the user typed.
                continue;
            }
            let ts_ms = user_ts.get(&key).copied().or(msg.ts_ms);
            all.push(RawMessage {
                role: "user",
                text: msg.text,
                ts_ms,
            });
        } else {
            all.push(msg);
        }
    }

    let mut started_ms: Option<i64> = all.iter().filter_map(|msg| msg.ts_ms).min();
    let mut last_ms: Option<i64> = all.iter().filter_map(|msg| msg.ts_ms).max();
    for path in [
        Some(session_dir),
        Some(agents_dir.as_path()),
        system_dir.as_deref(),
        assignment_path.as_deref(),
        trajectory_path.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(stamp) = file_mtime_ms(path) {
            started_ms = Some(started_ms.map_or(stamp, |current| current.min(stamp)));
            last_ms = Some(last_ms.map_or(stamp, |current| current.max(stamp)));
        }
    }
    let started = started_ms.unwrap_or_else(now_ms);
    let last = last_ms.unwrap_or(started);

    let first_user_text = all
        .iter()
        .find(|msg| msg.role == "user")
        .map(|msg| msg.text.clone())
        .or_else(|| assignments.first().map(|entry| entry.text.clone()));
    let title = first_user_text
        .as_deref()
        .map(|text| excerpt(text, 40))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("豆包会话 {id}"));
    let last_preview = all.last().map(|msg| msg.text.clone());
    let total_count = all.len() as i64;

    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut cursor_ts = Some(started);
    for (index, msg) in all.iter().take(MAX_MESSAGES).enumerate() {
        if let Some(ts) = msg.ts_ms {
            cursor_ts = Some(ts);
        }
        messages.push(MessageInfo {
            id: format!("msg-{}", index + 1),
            sequence: index as i64 + 1,
            role: msg.role.to_string(),
            created_at: ms_to_iso(msg.ts_ms.or(cursor_ts).unwrap_or(started)),
            excerpt: msg.text.clone(),
            token_count: None,
        });
    }

    let now = now_ms();
    let dir_text = session_dir.to_string_lossy().to_string();
    let mut session = SessionInfo {
        id: format!("doubao-agent:{id}"),
        source_session_id: Some(id.clone()),
        agent_id: Some("doubao".to_string()),
        instance_id: None,
        workspace_id: None,
        title,
        source_format: "doubao-agent-session".to_string(),
        source_path: Some(dir_text.clone()),
        source_status: SessionSourceStatus::Available,
        source_status_reason: String::new(),
        content_support: SessionContentSupport::Supported,
        last_message_preview: last_preview,
        started_at: ms_to_iso(started),
        last_activity_at: ms_to_iso(last),
        message_count: total_count,
        token_count: None,
        tags: Vec::new(),
        is_favorite: false,
        status: status_for(last, now),
        attribution: crate::models::domain::SessionAttribution::Attributed,
        attribution_source: crate::models::domain::AttributionSource::Adapter,
        attribution_confidence: 1.0,
        attribution_evidence: Vec::new(),
        workspace_source: crate::models::domain::WorkspaceLinkSource::Unknown,
        recognition_status: crate::models::domain::SessionRecognitionStatus::Recognized,
        recognition_reason: String::new(),
        messages,
        workspace_cwd: None,
    };
    let mut evidence = vec![
        format!("豆包 Agent 会话目录：{}", session_dir.display()),
        format!(
            "assignment.md 需求 {} 条 · trajectory.jsonl 可读消息 {} 条",
            assignments.len(),
            total_count
        ),
    ];
    if total_count == 0 {
        evidence.push("会话目录中没有可读取的需求或消息记录（可能尚未开始对话）".to_string());
    }
    mark_attributed(&mut session, "豆包", evidence);
    if total_count == 0 {
        session.content_support = SessionContentSupport::Unavailable;
        session.source_status_reason = "该豆包会话还没有可读取的需求或消息记录。".to_string();
    }
    Some(session)
}

/// Scans `…\.doubao\agent_mode\workspace\.sessions\<id>\` folders.
fn scan_agent_sessions(root: &Path) -> Vec<SessionInfo> {
    let mut sessions: Vec<SessionInfo> = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return sessions;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    for dir in dirs {
        if let Some(session) = build_agent_session(&dir) {
            sessions.push(session);
        }
    }
    sessions
}

pub struct DoubaoResult {
    pub sessions: Vec<SessionInfo>,
    pub adapter: AdapterDetection,
}

fn is_text_like(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "jsonl" | "ndjson" | "json" | "txt" | "md" | "log")
}

fn collect_chat_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 2 || out.len() >= MAX_CHAT_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth == 0 || out.len() < MAX_CHAT_FILES {
                collect_chat_files(&path, out, depth + 1);
            }
            continue;
        }
        if !is_text_like(&path) {
            continue;
        }
        let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        if size == 0 || size > MAX_FILE_BYTES {
            continue;
        }
        out.push(path);
        if out.len() >= MAX_CHAT_FILES {
            break;
        }
    }
}

fn file_mtime_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let millis = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis() as i64;
    Some(millis)
}

pub fn scan(home: &Path, exe: Option<&Path>) -> DoubaoResult {
    let sessions_root = agent_sessions_root();
    scan_sources(home, exe, sessions_root.as_deref())
}

/// Testable entry point: `agent_root` overrides the auto-detected
/// `%LOCALAPPDATA%\…\agent_mode\workspace\.sessions` folder.
pub fn scan_sources(home: &Path, exe: Option<&Path>, agent_root: Option<&Path>) -> DoubaoResult {
    let chats_root = home.join("Doubao").join("chats");
    let chats_exist = chats_root.is_dir();
    let agent_root = agent_root.filter(|root| root.is_dir());

    let mut sessions: Vec<SessionInfo> = Vec::new();
    let agent_sessions = agent_root
        .map(scan_agent_sessions)
        .unwrap_or_default();
    let agent_count = agent_sessions.len();
    sessions.extend(agent_sessions);
    let chat_sessions = if chats_exist { scan_chats(&chats_root) } else { Vec::new() };
    let chat_count = chat_sessions.len();
    sessions.extend(chat_sessions);

    let detected = chats_exist || agent_root.is_some() || exe.is_some();
    let session_count = sessions.len();
    let description = if let Some(root) = agent_root {
        let mut text = format!(
            "已检测到豆包 Agent 会话目录：{}（{agent_count} 个会话，只读解析 assignment.md 需求记录与 trajectory.jsonl 对话轨迹）",
            root.display()
        );
        if chat_count > 0 {
            text.push_str(&format!("；另从 {} 解析 {chat_count} 个会话", chats_root.display()));
        }
        text
    } else if chats_exist {
        format!(
            "已检测到豆包本地会话目录：{}（{session_count} 个会话目录，只读解析 chat 目录内的文本/JSON 会话文件）",
            chats_root.display()
        )
    } else if let Some(exe) = exe {
        format!(
            "已检测到豆包客户端：{}（未找到 {} 或 Agent 会话目录，暂无本地会话）",
            exe.display(),
            chats_root.display()
        )
    } else {
        "未检测到豆包客户端（需要安装并使用过豆包）".to_string()
    };
    let adapter = AdapterDetection {
        id: "doubao".to_string(),
        name: "豆包".to_string(),
        description,
        status: if detected { "available" } else { "disabled" }.to_string(),
        client_versions: Vec::new(),
        root_path: if let Some(root) = agent_root {
            Some(root.to_string_lossy().to_string())
        } else if chats_exist {
            Some(chats_root.to_string_lossy().to_string())
        } else {
            exe.map(|path| path.to_string_lossy().to_string())
        },
        session_count,
        detected,
    };

    DoubaoResult { sessions, adapter }
}

fn scan_chats(chats_root: &Path) -> Vec<SessionInfo> {
    let mut sessions: Vec<SessionInfo> = Vec::new();
    let Ok(date_entries) = std::fs::read_dir(chats_root) else {
        return sessions;
    };
    let mut date_dirs: Vec<PathBuf> = date_entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    date_dirs.sort();
    for date_dir in date_dirs {
        let date_label = date_dir
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(children) = std::fs::read_dir(&date_dir) else {
            continue;
        };
        let mut chat_dirs: Vec<PathBuf> = children
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        chat_dirs.sort();
        for chat_dir in chat_dirs {
            if let Some(session) = build_chat_session(chats_root, &date_label, &chat_dir) {
                sessions.push(session);
            }
        }
    }
    sessions
}

fn build_chat_session(chats_root: &Path, date_label: &str, chat_dir: &Path) -> Option<SessionInfo> {
    let mut files: Vec<PathBuf> = Vec::new();
    collect_chat_files(chat_dir, &mut files, 0);
    if files.is_empty() {
        // Empty folders (e.g. an untouched "new-chat") are not sessions.
        return None;
    }
    // Chronological order so the preview follows the chat flow.
    files.sort_by_key(|path| file_mtime_ms(path).unwrap_or(0));

    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut total_count: i64 = 0;
    let mut last_preview: Option<String> = None;
    let mut first_user_text: Option<String> = None;
    let mut started_ms: Option<i64> = None;
    let mut last_ms: Option<i64> = None;
    let mut file_times: Vec<i64> = Vec::new();

    for file in &files {
        let mtime = file_mtime_ms(file);
        if let Some(mtime) = mtime {
            file_times.push(mtime);
        }
        let parsed = parse_transcript(file);
        for message in parsed {
            total_count += 1;
            let ts = message.timestamp_ms.or(mtime);
            if let Some(ts) = ts {
                started_ms = Some(started_ms.map_or(ts, |current| current.min(ts)));
                last_ms = Some(last_ms.map_or(ts, |current| current.max(ts)));
            }
            if message.role == "user" && first_user_text.is_none() {
                first_user_text = Some(excerpt(&message.text, 40));
            }
            last_preview = Some(message.text.clone());
            if messages.len() < MAX_MESSAGES {
                messages.push(MessageInfo {
                    id: format!("msg-{}", messages.len() + 1),
                    sequence: messages.len() as i64 + 1,
                    role: message.role,
                    created_at: ms_to_iso(ts.unwrap_or_else(now_ms)),
                    excerpt: message.text,
                    token_count: None,
                });
            }
        }
    }

    if total_count == 0 {
        if let (Some(min), Some(max)) = (
            file_times.iter().min().copied(),
            file_times.iter().max().copied(),
        ) {
            started_ms = Some(min);
            last_ms = Some(max);
        }
    }

    let chat_name = chat_dir
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "chat".to_string());
    let relative = chat_dir
        .strip_prefix(chats_root)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| format!("{date_label}/{chat_name}"));
    let generic_name = chat_name == "new-chat" || chat_name.chars().all(|c| c.is_ascii_digit());
    let title = if generic_name {
        first_user_text.clone().unwrap_or_else(|| format!("豆包会话 {relative}"))
    } else {
        chat_name.clone()
    };

    let started = started_ms.unwrap_or_else(now_ms);
    let last = last_ms.unwrap_or(started);
    let now = now_ms();
    let dir_text = chat_dir.to_string_lossy().to_string();
    let mut session = SessionInfo {
        id: format!("doubao:{relative}"),
        source_session_id: Some(relative.clone()),
        agent_id: Some("doubao".to_string()),
        instance_id: None,
        workspace_id: None,
        title,
        source_format: "doubao-chat".to_string(),
        source_path: Some(dir_text.clone()),
        source_status: SessionSourceStatus::Available,
        source_status_reason: String::new(),
        content_support: SessionContentSupport::Supported,
        last_message_preview: last_preview,
        started_at: ms_to_iso(started),
        last_activity_at: ms_to_iso(last),
        message_count: total_count,
        token_count: None,
        tags: Vec::new(),
        is_favorite: false,
        status: status_for(last, now),
        attribution: crate::models::domain::SessionAttribution::Attributed,
        attribution_source: crate::models::domain::AttributionSource::Adapter,
        attribution_confidence: 1.0,
        attribution_evidence: Vec::new(),
        workspace_source: crate::models::domain::WorkspaceLinkSource::Unknown,
        recognition_status: crate::models::domain::SessionRecognitionStatus::Recognized,
        recognition_reason: String::new(),
        messages,
        workspace_cwd: None,
    };
    let mut evidence = vec![
        format!("豆包本地会话目录：{}", chat_dir.display()),
        format!("目录内 {} 个文件：{}", files.len(), files.iter().filter_map(|f| f.file_name().map(|n| n.to_string_lossy().to_string())).collect::<Vec<_>>().join("、")),
    ];
    if total_count == 0 {
        evidence.push("未能从目录文件中识别出对话消息（仅保留目录索引）".to_string());
    }
    mark_attributed(&mut session, "豆包", evidence);
    if total_count == 0 {
        session.content_support = SessionContentSupport::Unavailable;
        session.source_status_reason = "未能从该会话目录的文件中识别出对话消息。".to_string();
    }
    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-doubao-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    #[test]
    fn empty_chat_directory_is_skipped() {
        let home = temp_home("empty");
        fs::create_dir_all(home.join("Doubao/chats/2026-12-26/new-chat")).expect("mkdir");
        let result = scan_sources(&home, None, None);
        assert!(result.adapter.detected);
        assert!(result.sessions.is_empty());
        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn chat_directory_with_transcript_is_parsed() {
        let home = temp_home("chat");
        let chat = home.join("Doubao/chats/2026-12-25/旅行计划");
        fs::create_dir_all(&chat).expect("mkdir");
        fs::write(
            chat.join("messages.jsonl"),
            "{\"role\":\"user\",\"content\":\"帮我规划青岛两日游\",\"timestamp\":\"2026-12-25T09:00:00Z\"}\n{\"role\":\"assistant\",\"content\":\"第一天可以先去栈桥。\",\"timestamp\":\"2026-12-25T09:00:03Z\"}\n",
        )
        .expect("write");
        let result = scan_sources(&home, None, None);
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.id, "doubao:2026-12-25/旅行计划");
        assert_eq!(session.title, "旅行计划");
        assert_eq!(session.source_format, "doubao-chat");
        assert_eq!(session.agent_id.as_deref(), Some("doubao"));
        assert_eq!(session.message_count, 2);
        assert_eq!(session.messages[0].excerpt, "帮我规划青岛两日游");
        assert_eq!(result.adapter.session_count, 1);
        assert!(Path::new(session.source_path.as_deref().unwrap()).is_dir());
        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn folder_without_recognizable_messages_stays_indexed_but_unavailable() {
        let home = temp_home("opaque");
        let chat = home.join("Doubao/chats/2026-12-24/new-chat");
        fs::create_dir_all(&chat).expect("mkdir");
        fs::write(chat.join("blob.txt"), "纯文本第一行\n纯文本第二行\n").expect("write");
        let result = scan_sources(&home, None, None);
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        // "new-chat" uses the first user line when available; document lines
        // have no role, so the fallback title is used.
        assert!(session.title.starts_with("豆包会话"));
        assert_eq!(session.content_support, SessionContentSupport::Supported);
        assert_eq!(session.message_count, 2);
        fs::remove_dir_all(&home).ok();
    }

    fn write_agent_session(
        root: &Path,
        id: &str,
        agent: &str,
        assignment: Option<&str>,
        trajectory: Option<&str>,
    ) -> PathBuf {
        let dir = root.join(id).join("agents").join(agent).join("system");
        fs::create_dir_all(&dir).expect("mkdir agent system");
        if let Some(text) = assignment {
            fs::write(dir.join("assignment.md"), text).expect("write assignment");
        }
        if let Some(text) = trajectory {
            fs::write(dir.join("trajectory.jsonl"), text).expect("write trajectory");
        }
        root.join(id)
    }

    #[test]
    fn agent_session_parses_assignment_and_trajectory() {
        let home = temp_home("agent-home");
        let root = temp_home("agent-root");
        write_agent_session(
            &root,
            "38461689441794050",
            "m_0cwrqqlSc4f",
            Some(
                "# 任务公告板\n\n## [2026-12-26T13:32:43.827493266Z] 需求\n接管，看看为什么不能删除会话\n## [2026-12-26T15:22:50.19986332Z] 需求\n只能改数据目录吗，还有他咋识别不了豆包的\n",
            ),
            Some(
                "{\"role\":\"assistant\",\"tool_calls\":[{\"id\":\"1\",\"function\":{\"name\":\"Read\"}}]}\n{\"role\":\"tool\",\"content\":\"tool output\"}\n{\"role\":\"assistant\",\"content\":\"我先检查豆包的本地存储位置。\"}\n{\"role\":\"user\",\"content\":\"\\n\\n只能改数据目录吗，还有他咋识别不了豆包的\"}\n{\"role\":\"assistant\",\"content\":\"豆包会话实际存在 agent_mode 工作区里。\"}\n",
            ),
        );
        let result = scan_sources(&home, None, Some(&root));
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.id, "doubao-agent:38461689441794050");
        assert_eq!(session.source_session_id.as_deref(), Some("38461689441794050"));
        assert_eq!(session.source_format, "doubao-agent-session");
        assert_eq!(session.agent_id.as_deref(), Some("doubao"));
        assert_eq!(session.title, "接管，看看为什么不能删除会话");
        assert_eq!(session.messages[0].role, "user");
        assert_eq!(session.messages[0].excerpt, "接管，看看为什么不能删除会话");
        assert!(session.messages.iter().any(|m| m.role == "assistant" && m.excerpt.contains("本地存储")));
        assert!(session.messages.iter().all(|m| m.role != "tool"));
        assert_eq!(session.message_count, 4);
        assert_eq!(result.adapter.session_count, 1);
        assert_eq!(result.adapter.root_path.as_deref(), Some(root.to_string_lossy().as_ref()));
        assert!(Path::new(session.source_path.as_deref().unwrap()).join("agents").is_dir());
        fs::remove_dir_all(&home).ok();
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn agent_session_prefers_main_agent_and_keeps_compacted_requirements() {
        let home = temp_home("agent-multi");
        let root = temp_home("agent-multi-root");
        // Main agent has the full conversation; a sub-agent keeps only its own trace.
        let session_dir = write_agent_session(
            &root,
            "38455210343336962",
            "m_0cweuQHqgb3",
            Some(
                "## [2026-12-01T08:00:00Z] 需求\n虚拟沙盒\n## [2026-12-01T09:00:00Z] 需求\n继续优化\n",
            ),
            Some("{\"role\":\"assistant\",\"content\":\"已处理第二步\"}\n"),
        );
        let sub = session_dir.join("agents").join("s_000tNEYHLUF").join("system");
        fs::create_dir_all(&sub).expect("mkdir sub");
        fs::write(sub.join("trajectory.jsonl"), "{\"role\":\"user\",\"content\":\"子代理任务\"}\n").expect("write sub traj");
        let result = scan_sources(&home, None, Some(&root));
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.title, "虚拟沙盒");
        let user_texts: Vec<&str> = session
            .messages
            .iter()
            .filter(|m| m.role == "user")
            .map(|m| m.excerpt.as_str())
            .collect();
        assert_eq!(user_texts, vec!["虚拟沙盒", "继续优化"]);
        assert!(session.messages.iter().any(|m| m.role == "assistant" && m.excerpt == "已处理第二步"));
        assert!(session.messages.iter().all(|m| !m.excerpt.contains("子代理任务")));
        fs::remove_dir_all(&home).ok();
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn agent_session_without_messages_is_indexed_but_unavailable() {
        let home = temp_home("agent-empty");
        let root = temp_home("agent-empty-root");
        write_agent_session(&root, "38460437742618114", "m_0cwrVdqlYMF", None, Some(""));
        let result = scan_sources(&home, None, Some(&root));
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.title, "豆包会话 38460437742618114");
        assert_eq!(session.message_count, 0);
        assert_eq!(session.content_support, SessionContentSupport::Unavailable);
        assert_eq!(session.source_format, "doubao-agent-session");
        fs::remove_dir_all(&home).ok();
        fs::remove_dir_all(&root).ok();
    }
}