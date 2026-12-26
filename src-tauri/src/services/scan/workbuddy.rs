//! WorkBuddy session adapter — read-only.
//!
//! Source layout: `~/.workbuddy/projects/<workspace-folder>/<session-uuid>.jsonl`
//! (each `*.file-rollback.ndjson` file is ignored).
//!
//! Line types used:
//! * `{"type":"message","role":"user"|"assistant","content":[{"type":"input_text"|"output_text","text":"..."}]}`
//! * `{"type":"ai-title","aiTitle":"...","cwd":"..."}`
//! * `{"type":"file-history-snapshot",...,"cwd":"..."}` (cwd)
//! Timestamps are Unix milliseconds. Nothing is written to WorkBuddy folders.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::environment::{AdapterDetection, MessageInfo, SessionInfo};

use super::{
    content_text, excerpt, mark_attributed, ms_to_iso, now_ms, quick_number_field,
    quick_string_field, status_for, strip_system_reminders, walk_files, workspace_id_for,
};

const MAX_PREVIEWS: usize = 80;

pub struct WorkBuddyResult {
    pub sessions: Vec<SessionInfo>,
    pub adapter: AdapterDetection,
}

pub fn scan(home: &Path) -> WorkBuddyResult {
    let root = home.join(".workbuddy").join("projects");
    let mut files: Vec<PathBuf> = Vec::new();
    walk_files(
        &root,
        &|path| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            path.extension().and_then(|e| e.to_str()) == Some("jsonl")
                && !name.contains(".file-rollback")
                && !name.starts_with('.')
        },
        &mut files,
    );
    files.sort();

    let mut sessions = Vec::new();
    for file in &files {
        if let Some(session) = parse_session_file(file) {
            sessions.push(session);
        }
    }

    let detected = root.is_dir();
    let session_count = sessions.len();
    let adapter = AdapterDetection {
        id: "workbuddy".to_string(),
        name: "WorkBuddy".to_string(),
        description: if detected {
            format!(
                "已检测到 WorkBuddy 数据目录：{}（{session_count} 个会话，只读解析 jsonl）",
                root.display()
            )
        } else {
            format!("未检测到 {}（需要安装并使用过 WorkBuddy）", root.display())
        },
        status: if detected { "available" } else { "disabled" }.to_string(),
        client_versions: Vec::new(),
        root_path: detected.then(|| root.to_string_lossy().to_string()),
        session_count,
        detected,
    };

    WorkBuddyResult { sessions, adapter }
}

fn parse_session_file(path: &Path) -> Option<SessionInfo> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();

    let file_stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .to_string();
    let folder_name = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();

    let mut session_id = file_stem.clone();
    let mut title: Option<String> = None;
    let mut cwd: Option<String> = None;
    let mut started_ms: Option<i64> = None;
    let mut last_ms: Option<i64> = None;
    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut message_count: i64 = 0;
    let mut first_user_text: Option<String> = None;
    let mut last_preview: Option<String> = None;
    let mut parse_failed = false;

    loop {
        line.clear();
        let read = reader.read_line(&mut line).ok()?;
        if read == 0 {
            break;
        }
        let raw = line.trim();
        if raw.is_empty() {
            continue;
        }

        if let Some(ms) = quick_number_field(raw, "timestamp") {
            started_ms = Some(match started_ms {
                Some(current) => current.min(ms),
                None => ms,
            });
            last_ms = Some(match last_ms {
                Some(current) => current.max(ms),
                None => ms,
            });
        }

        if cwd.is_none() && raw.contains("\"cwd\":\"") {
            cwd = quick_string_field(raw, "cwd").filter(|value| !value.trim().is_empty());
        }

        if raw.contains("\"type\":\"ai-title\"") {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                if let Some(ai_title) = value.get("aiTitle").and_then(Value::as_str) {
                    if !ai_title.trim().is_empty() {
                        title = Some(ai_title.trim().to_string());
                    }
                }
                if let Some(sid) = value.get("sessionId").and_then(Value::as_str) {
                    if !sid.trim().is_empty() {
                        session_id = sid.to_string();
                    }
                }
            }
            continue;
        }

        if raw.contains("\"type\":\"session-meta\"") {
            if let Some(sid) = quick_string_field(raw, "sessionId") {
                if !sid.trim().is_empty() {
                    session_id = sid;
                }
            }
            continue;
        }

        if raw.contains("\"type\":\"message\"") && (raw.contains("\"role\":\"user\"") || raw.contains("\"role\":\"assistant\"")) {
            match serde_json::from_str::<Value>(raw) {
                Ok(value) => {
                    let role = value.get("role").and_then(Value::as_str).unwrap_or("");
                    if role == "user" || role == "assistant" {
                        let raw_text = content_text(&value);
                        let text = if role == "user" {
                            strip_system_reminders(&raw_text)
                        } else {
                            raw_text.trim().to_string()
                        };
                        if !text.is_empty() {
                            message_count += 1;
                            let created = value
                                .get("timestamp")
                                .and_then(Value::as_i64)
                                .unwrap_or_else(|| last_ms.unwrap_or_else(now_ms));
                            let snippet = excerpt(&text, 280);
                            if role == "user" && first_user_text.is_none() {
                                first_user_text = Some(excerpt(&text, 60));
                            }
                            last_preview = Some(snippet.clone());
                            if messages.len() < MAX_PREVIEWS {
                                messages.push(MessageInfo {
                                    id: format!("msg-{}", messages.len() + 1),
                                    sequence: messages.len() as i64 + 1,
                                    role: role.to_string(),
                                    created_at: ms_to_iso(created),
                                    excerpt: snippet,
                                    token_count: None,
                                });
                            }
                        }
                    }
                }
                Err(_) => {
                    parse_failed = true;
                }
            }
            continue;
        }
    }

    if session_id.is_empty() {
        session_id = folder_name.clone();
    }
    if session_id.is_empty() {
        return None;
    }

    let started = started_ms.unwrap_or_else(now_ms);
    let last = last_ms.unwrap_or(started);
    let short: String = session_id.chars().take(8).collect();
    let title = title
        .or_else(|| first_user_text.clone())
        .unwrap_or_else(|| format!("WorkBuddy 会话 {short}"));
    let workspace_id = cwd
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(workspace_id_for);

    let mut session = SessionInfo {
        id: format!("workbuddy:{session_id}"),
        source_session_id: Some(session_id.clone()),
        agent_id: Some("workbuddy".to_string()),
        instance_id: None,
        workspace_id,
        title,
        source_format: "workbuddy-jsonl".to_string(),
        source_path: Some(path.to_string_lossy().to_string()),
        source_status: crate::models::domain::SessionSourceStatus::Available,
        source_status_reason: String::new(),
        content_support: crate::models::domain::SessionContentSupport::Supported,
        last_message_preview: last_preview,
        started_at: ms_to_iso(started),
        last_activity_at: ms_to_iso(last),
        message_count,
        token_count: None,
        tags: Vec::new(),
        is_favorite: false,
        status: status_for(last, now_ms()),
        attribution: crate::models::domain::SessionAttribution::Attributed,
        attribution_source: crate::models::domain::AttributionSource::Adapter,
        attribution_confidence: 1.0,
        attribution_evidence: Vec::new(),
        workspace_source: crate::models::domain::WorkspaceLinkSource::Metadata,
        recognition_status: crate::models::domain::SessionRecognitionStatus::Recognized,
        recognition_reason: String::new(),
        messages,
        workspace_cwd: cwd.clone(),
    };

    let mut evidence = vec![format!("WorkBuddy 会话文件：{}", path.display())];
    if !folder_name.is_empty() {
        evidence.push(format!("工作空间目录：{folder_name}"));
    }
    mark_attributed(&mut session, "WorkBuddy", evidence);
    if parse_failed {
        session.recognition_reason = "部分会话行无法解析，已跳过（不影响其余内容）".to_string();
    }

    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-wb-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    #[test]
    fn parses_workbuddy_jsonl_into_session() {
        let home = temp_home("parse");
        let project = home.join(".workbuddy/projects/E-Work-Demo");
        fs::create_dir_all(&project).expect("mkdir project");
        let lines = [
            "{\"type\":\"session-meta\",\"id\":\"x\",\"sessionId\":\"6f2425d8-5997-4388-9372-4395cf4fd7c9\",\"timestamp\":1795168246028,\"meta\":{}}",
            "{\"id\":\"u1\",\"timestamp\":1795168244650,\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"<system-reminder data-role=\\\"user-context\\\">\\n<user_info>\\nWorkspace Folder: E:/Work/Demo\\n</user_info>\\n</system-reminder>\\n帮我梳理目录结构\"}]}",
            "{\"id\":\"a1\",\"timestamp\":1795168250000,\"type\":\"message\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"好的，目录如下\"}]}",
            "{\"timestamp\":1795168245000,\"type\":\"file-history-snapshot\",\"snapshot\":{\"trackedFileBackups\":{}},\"cwd\":\"E:\\\\Work\\\\Demo\"}",
            "{\"id\":\"t1\",\"timestamp\":1795168260000,\"type\":\"ai-title\",\"aiTitle\":\"梳理目录结构\",\"sessionId\":\"6f2425d8-5997-4388-9372-4395cf4fd7c9\",\"cwd\":\"E:\\\\Work\\\\Demo\"}",
        ];
        fs::write(
            project.join("6f2425d8-5997-4388-9372-4395cf4fd7c9.jsonl"),
            lines.join("\n") + "\n",
        )
        .expect("write session");
        // Rollback files must be ignored.
        fs::write(project.join("6f2425d8-5997-4388-9372-4395cf4fd7c9.file-rollback.ndjson"), "not json\n").expect("write rollback");

        let result = scan(&home);
        assert_eq!(result.adapter.session_count, 1);
        let session = &result.sessions[0];
        assert_eq!(session.id, "workbuddy:6f2425d8-5997-4388-9372-4395cf4fd7c9");
        assert_eq!(session.agent_id.as_deref(), Some("workbuddy"));
        assert_eq!(session.title, "梳理目录结构");
        assert_eq!(
            session.workspace_id.as_deref(),
            Some(super::workspace_id_for("E:\\Work\\Demo").as_str())
        );
        assert_eq!(session.message_count, 2);
        assert_eq!(session.messages[0].excerpt, "帮我梳理目录结构");
        assert_eq!(session.messages[1].excerpt, "好的，目录如下");
        assert_eq!(session.last_message_preview.as_deref(), Some("好的，目录如下"));
        assert_eq!(session.source_format, "workbuddy-jsonl");
        assert!(result.adapter.detected);

        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn adapter_is_disabled_without_workbuddy_directory() {
        let home = temp_home("missing");
        let result = scan(&home);
        assert!(!result.adapter.detected);
        assert!(result.sessions.is_empty());
        fs::remove_dir_all(&home).ok();
    }
}
