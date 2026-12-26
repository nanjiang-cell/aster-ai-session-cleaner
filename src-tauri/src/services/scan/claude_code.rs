//! Claude Code session adapter — read-only.
//!
//! Source layout: `~/.claude/projects/<encoded-cwd>/<session-uuid>.jsonl`
//! Each line is a JSON record; conversation turns have `type` =
//! `user` | `assistant` with a `message` object (Anthropic Messages format),
//! `sessionId`, `cwd` and `timestamp`. `type: "summary"` lines carry the
//! generated conversation summary used as the session title. Nothing is
//! written to the `.claude` folder.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::environment::{AdapterDetection, MessageInfo, SessionInfo};

use super::{
    content_text, excerpt, iso_to_ms, mark_attributed, ms_to_iso, now_ms, quick_string_field,
    status_for, strip_system_reminders, workspace_id_for,
};

const MAX_PREVIEWS: usize = 80;

pub struct ClaudeCodeResult {
    pub sessions: Vec<SessionInfo>,
    pub adapter: AdapterDetection,
}

pub fn scan(home: &Path) -> ClaudeCodeResult {
    let root = home.join(".claude");
    let projects = root.join("projects");
    let mut files: Vec<PathBuf> = Vec::new();
    walk_session_files(&projects, &mut files, 0);
    files.sort();

    let mut sessions: Vec<SessionInfo> = Vec::new();
    let mut versions: Vec<String> = Vec::new();
    for file in &files {
        if let Some((session, version)) = parse_session_file(file) {
            if let Some(version) = version {
                if !version.is_empty() && !versions.contains(&version) {
                    versions.push(version);
                }
            }
            sessions.push(session);
        }
    }

    let detected = projects.is_dir();
    let session_count = sessions.len();
    let adapter = AdapterDetection {
        id: "claude-code".to_string(),
        name: "Claude Code".to_string(),
        description: if detected {
            format!(
                "已检测到 Claude Code 数据目录：{}（{session_count} 个会话，只读解析 projects/*.jsonl）",
                root.display()
            )
        } else {
            format!("未检测到 {}（需要安装并运行过 Claude Code）", projects.display())
        },
        status: if detected { "available" } else { "disabled" }.to_string(),
        client_versions: versions,
        root_path: detected.then(|| root.to_string_lossy().to_string()),
        session_count,
        detected,
    };

    ClaudeCodeResult { sessions, adapter }
}

/// Collects `*.jsonl` transcript files under `~/.claude/projects`, skipping
/// sub-agent transcripts (`subagents/` folders and `agent-*.jsonl` files).
fn walk_session_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 4 || out.len() >= 4_000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if name == "subagents" || name == "tool-results" {
                continue;
            }
            walk_session_files(&path, out, depth + 1);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") && !name.starts_with("agent-") {
            out.push(path);
        }
    }
}

fn parse_session_file(path: &Path) -> Option<(SessionInfo, Option<String>)> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();

    let mut session_id: Option<String> = None;
    let mut cwd: Option<String> = None;
    let mut version: Option<String> = None;
    let mut summary_title: Option<String> = None;
    let mut first_user_text: Option<String> = None;
    let mut started_ms: Option<i64> = None;
    let mut last_ms: Option<i64> = None;
    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut message_count: i64 = 0;
    let mut last_preview: Option<String> = None;
    let mut total_tokens: Option<i64> = None;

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

        if let Some(ts) = quick_string_field(raw, "timestamp") {
            if let Some(ms) = iso_to_ms(&ts) {
                started_ms = Some(started_ms.map_or(ms, |current| current.min(ms)));
                last_ms = Some(last_ms.map_or(ms, |current| current.max(ms)));
            }
        }
        if session_id.is_none() {
            if let Some(id) = quick_string_field(raw, "sessionId") {
                if !id.trim().is_empty() {
                    session_id = Some(id);
                }
            }
        }
        if cwd.is_none() {
            if let Some(value) = quick_string_field(raw, "cwd") {
                if !value.trim().is_empty() {
                    cwd = Some(value);
                }
            }
        }

        // Summary records carry the generated conversation title.
        if raw.contains("\"summary\"") && !raw.contains("\"message\"") {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                if value.get("type").and_then(Value::as_str) == Some("summary") {
                    if let Some(summary) = value.get("summary").and_then(Value::as_str) {
                        if !summary.trim().is_empty() {
                            summary_title = Some(summary.trim().to_string());
                        }
                    }
                    continue;
                }
            }
        }

        if !(raw.contains("\"type\":\"user\"") || raw.contains("\"type\":\"assistant\"")) {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        if value.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if version.is_none() {
            if let Some(found) = value.get("version").and_then(Value::as_str) {
                version = Some(found.to_string());
            }
        }
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let role = match kind {
            "user" => "user",
            "assistant" => "assistant",
            _ => continue,
        };
        let Some(message) = value.get("message") else {
            continue;
        };
        let text = content_text(message);
        let text = if role == "user" {
            let cleaned = strip_system_reminders(&text);
            // Local slash-command echoes are not real user turns.
            if cleaned.starts_with("<command-name>") || cleaned.starts_with("<local-command") {
                String::new()
            } else {
                cleaned.trim().to_string()
            }
        } else {
            text.trim().to_string()
        };
        if kind == "assistant" {
            if let Some(usage) = message.get("usage") {
                let tokens = usage.get("input_tokens").and_then(Value::as_i64).unwrap_or(0)
                    + usage.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
                if tokens > 0 {
                    total_tokens = Some(total_tokens.unwrap_or(0) + tokens);
                }
            }
        }
        if text.is_empty() {
            continue;
        }
        message_count += 1;
        let created = value
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(iso_to_ms)
            .map(ms_to_iso)
            .unwrap_or_else(|| ms_to_iso(last_ms.unwrap_or_else(now_ms)));
        let snippet = excerpt(&text, 280);
        if role == "user" && first_user_text.is_none() {
            first_user_text = Some(excerpt(&text, 40));
        }
        last_preview = Some(snippet.clone());
        if messages.len() < MAX_PREVIEWS {
            messages.push(MessageInfo {
                id: format!("msg-{}", messages.len() + 1),
                sequence: messages.len() as i64 + 1,
                role: role.to_string(),
                created_at: created,
                excerpt: snippet,
                token_count: None,
            });
        }
    }

    let session_id = session_id.or_else(|| {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .filter(|stem| !stem.is_empty())
    })?;
    if session_id.trim().is_empty() {
        return None;
    }
    let short: String = session_id.chars().take(8).collect();
    let title = summary_title
        .or(first_user_text)
        .unwrap_or_else(|| format!("Claude Code 会话 {short}"));

    let started = started_ms.unwrap_or_else(now_ms);
    let last = last_ms.unwrap_or(started);
    let now = now_ms();
    let workspace_id = cwd
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(workspace_id_for);

    let mut session = SessionInfo {
        id: format!("claude-code:{session_id}"),
        source_session_id: Some(session_id.clone()),
        agent_id: Some("claude-code".to_string()),
        instance_id: None,
        workspace_id,
        title,
        source_format: "claude-code-jsonl".to_string(),
        source_path: Some(path.to_string_lossy().to_string()),
        source_status: crate::models::domain::SessionSourceStatus::Available,
        source_status_reason: String::new(),
        content_support: crate::models::domain::SessionContentSupport::Supported,
        last_message_preview: last_preview,
        started_at: ms_to_iso(started),
        last_activity_at: ms_to_iso(last),
        message_count,
        token_count: total_tokens,
        tags: Vec::new(),
        is_favorite: false,
        status: status_for(last, now),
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
    let mut evidence = vec![format!("Claude Code 会话文件：{}", path.display())];
    if let Some(version) = &version {
        evidence.push(format!("Claude Code 版本：{version}"));
    }
    if let Some(cwd) = &cwd {
        evidence.push(format!("工作目录：{cwd}"));
    }
    mark_attributed(&mut session, "Claude Code", evidence);
    Some((session, version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-claude-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    #[test]
    fn parses_claude_code_project_transcript() {
        let home = temp_home("parse");
        let project = home.join(".claude/projects/-E-Work-Demo");
        fs::create_dir_all(&project).expect("mkdir project");
        let lines = [
            r#"{"type":"summary","summary":"修复登录接口的单元测试","leafUuid":"u1"}"#,
            r#"{"parentUuid":null,"isSidechain":false,"cwd":"E:\\Work\\Demo","sessionId":"5b1c-test","version":"2.0.1","type":"user","message":{"role":"user","content":"帮我看看这个报错\n<system-reminder>hidden</system-reminder>"},"uuid":"u1","timestamp":"2026-12-24T10:00:00.000Z"}"#,
            r#"{"parentUuid":"u1","isSidechain":false,"cwd":"E:\\Work\\Demo","sessionId":"5b1c-test","version":"2.0.1","type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"好的，我先检查测试文件。"},{"type":"tool_use","name":"Read","input":{}}],"usage":{"input_tokens":120,"output_tokens":30}},"uuid":"u2","timestamp":"2026-12-24T10:00:05.000Z"}"#,
            r#"{"parentUuid":"u2","isSidechain":false,"cwd":"E:\\Work\\Demo","sessionId":"5b1c-test","version":"2.0.1","type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"ok"}]},"uuid":"u3","timestamp":"2026-12-24T10:00:06.000Z"}"#,
        ];
        fs::write(project.join("5b1c-test.jsonl"), lines.join("\n") + "\n").expect("write transcript");
        // Sub-agent transcript must be ignored.
        fs::create_dir_all(project.join("subagents")).expect("mkdir subagents");
        fs::write(project.join("subagents/agent-1.jsonl"), lines[2]).expect("write subagent");

        let result = scan(&home);
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.id, "claude-code:5b1c-test");
        assert_eq!(session.agent_id.as_deref(), Some("claude-code"));
        assert_eq!(session.title, "修复登录接口的单元测试");
        assert_eq!(session.source_format, "claude-code-jsonl");
        assert_eq!(session.workspace_id.as_deref(), Some(workspace_id_for("E:\\Work\\Demo").as_str()));
        assert_eq!(session.message_count, 2);
        assert_eq!(session.messages.len(), 2);
        assert_eq!(session.messages[0].excerpt, "帮我看看这个报错");
        assert_eq!(session.messages[1].role, "assistant");
        assert!(session.messages[1].excerpt.contains("检查测试文件"));
        assert_eq!(session.token_count, Some(150));
        assert!(result.adapter.detected);
        assert!(result.adapter.client_versions.contains(&"2.0.1".to_string()));
        assert_eq!(result.adapter.session_count, 1);

        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn adapter_is_disabled_without_projects_directory() {
        let home = temp_home("missing");
        let result = scan(&home);
        assert!(!result.adapter.detected);
        assert!(result.sessions.is_empty());
        fs::remove_dir_all(&home).ok();
    }
}