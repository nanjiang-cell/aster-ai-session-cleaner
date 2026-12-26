//! Codex (CLI / Desktop) session adapter — read-only.
//!
//! Source layout: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`
//! Titles: `~/.codex/session_index.jsonl` (`{"id","thread_name","updated_at"}`).
//! Each rollout starts with a `session_meta` line carrying `session_id` and
//! `cwd`; user/assistant messages are `response_item` lines with
//! `payload.type == "message"`. Nothing is written to the Codex folders.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::environment::{AdapterDetection, MessageInfo, SessionInfo};

use super::{
    content_text, excerpt, is_codex_wrapper, iso_to_ms, mark_attributed, ms_to_iso, now_ms,
    quick_string_field, status_for, walk_files, workspace_id_for,
};

const MAX_PREVIEWS: usize = 80;

pub struct CodexResult {
    pub sessions: Vec<SessionInfo>,
    pub adapter: AdapterDetection,
}

struct Meta {
    session_id: String,
    cwd: Option<String>,
    started_iso: Option<String>,
    originator: Option<String>,
    cli_version: Option<String>,
    source: Option<String>,
}

pub fn scan(home: &Path) -> CodexResult {
    let root = home.join(".codex");
    let titles = read_thread_titles(&root.join("session_index.jsonl"));
    let mut files: Vec<PathBuf> = Vec::new();
    walk_files(
        &root.join("sessions"),
        &|path| path.extension().and_then(|ext| ext.to_str()) == Some("jsonl"),
        &mut files,
    );
    walk_files(
        &root.join("archived_sessions"),
        &|path| path.extension().and_then(|ext| ext.to_str()) == Some("jsonl"),
        &mut files,
    );
    files.sort();

    let mut sessions = Vec::new();
    let mut versions: Vec<String> = Vec::new();
    for file in &files {
        if let Some((session, version)) = parse_session_file(file, &titles) {
            if let Some(version) = version {
                if !version.is_empty() && !versions.contains(&version) {
                    versions.push(version);
                }
            }
            sessions.push(session);
        }
    }

    let detected = root.join("sessions").is_dir();
    let session_count = sessions.len();
    let adapter = AdapterDetection {
        id: "codex".to_string(),
        name: "ChatGPT".to_string(),
        description: if detected {
            format!(
                "已检测到 Codex 数据目录：{}（{session_count} 个会话，只读解析 rollout jsonl）",
                root.display()
            )
        } else {
            format!("未检测到 {}（需要安装并运行过 Codex）", root.join("sessions").display())
        },
        status: if detected { "available" } else { "disabled" }.to_string(),
        client_versions: versions,
        root_path: detected.then(|| root.to_string_lossy().to_string()),
        session_count,
        detected,
    };

    CodexResult { sessions, adapter }
}

fn read_thread_titles(path: &Path) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    let Ok(file) = File::open(path) else {
        return titles;
    };
    let reader = BufReader::new(file);
    for line in reader.lines().map_while(Result::ok) {
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = value.get("id").and_then(Value::as_str) else {
            continue;
        };
        if let Some(name) = value.get("thread_name").and_then(Value::as_str) {
            if !name.trim().is_empty() {
                // Later entries override earlier ones (thread renames).
                titles.insert(id.to_string(), name.trim().to_string());
            }
        }
    }
    titles
}

fn parse_meta(line: &str) -> Option<Meta> {
    let value: Value = serde_json::from_str(line).ok()?;
    let payload = value.get("payload")?;
    let session_id = payload
        .get("session_id")
        .and_then(Value::as_str)
        .or_else(|| payload.get("id").and_then(Value::as_str))?
        .to_string();
    Some(Meta {
        session_id,
        cwd: payload.get("cwd").and_then(Value::as_str).map(str::to_string),
        started_iso: payload.get("timestamp").and_then(Value::as_str).map(str::to_string),
        originator: payload.get("originator").and_then(Value::as_str).map(str::to_string),
        cli_version: payload.get("cli_version").and_then(Value::as_str).map(str::to_string),
        source: payload.get("source").and_then(Value::as_str).map(str::to_string),
    })
}

fn parse_session_file(path: &Path, titles: &HashMap<String, String>) -> Option<(SessionInfo, Option<String>)> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();

    let mut meta: Option<Meta> = None;
    let mut started_ms: Option<i64> = None;
    let mut last_ms: Option<i64> = None;
    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut message_count: i64 = 0;
    let mut last_preview: Option<String> = None;
    let mut first_user_text: Option<String> = None;
    let mut total_tokens: Option<i64> = None;
    let mut conversation_id: Option<String> = None;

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

        // Timestamp on every record: fast extraction without a full parse.
        if let Some(ts) = quick_string_field(raw, "timestamp") {
            if let Some(ms) = iso_to_ms(&ts) {
                started_ms = Some(match started_ms {
                    Some(current) => current.min(ms),
                    None => ms,
                });
                last_ms = Some(match last_ms {
                    Some(current) => current.max(ms),
                    None => ms,
                });
            }
        }

        if meta.is_none() && raw.contains("\"session_meta\"") {
            meta = parse_meta(raw);
            if let Some(meta) = &meta {
                if let Some(version) = &meta.cli_version {
                    let _ = version;
                }
                if let Some(ms) = meta
                    .started_iso
                    .as_deref()
                    .and_then(iso_to_ms)
                {
                    started_ms = Some(match started_ms {
                        Some(current) => current.min(ms),
                        None => ms,
                    });
                }
                conversation_id = Some(meta.session_id.clone());
                if let Some(originator) = &meta.originator {
                    if originator.to_lowercase().contains("desktop") {
                        // Desktop-originated threads share the same rollout format.
                    }
                }
                if let Some(source) = &meta.source {
                    let _ = source;
                }
            }
            continue;
        }

        if raw.contains("\"response_item\"") && raw.contains("\"type\":\"message\"") {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                let payload = &value["payload"];
                let role = payload.get("role").and_then(Value::as_str).unwrap_or("");
                if role == "user" || role == "assistant" {
                    let text = content_text(payload);
                    let text = if role == "user" {
                        if is_codex_wrapper(&text) {
                            String::new()
                        } else {
                            text.trim().to_string()
                        }
                    } else {
                        text.trim().to_string()
                    };
                    if !text.is_empty() {
                        message_count += 1;
                        let created = value
                            .get("timestamp")
                            .and_then(Value::as_str)
                            .and_then(iso_to_ms)
                            .map(ms_to_iso)
                            .unwrap_or_else(|| ms_to_iso(last_ms.unwrap_or_else(now_ms)));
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
                                created_at: created,
                                excerpt: snippet,
                                token_count: None,
                            });
                        }
                    }
                }
            }
            continue;
        }

        if raw.contains("\"token_count\"") {
            if let Ok(value) = serde_json::from_str::<Value>(raw) {
                if let Some(total) = value["payload"]["info"]["total_token_usage"]["total_tokens"].as_i64() {
                    total_tokens = Some(total);
                }
            }
        }
    }

    let meta = meta?;
    let session_id = conversation_id.unwrap_or_else(|| meta.session_id.clone());
    if session_id.trim().is_empty() {
        return None;
    }
    let short: String = session_id.chars().take(8).collect();
    let title = titles
        .get(&session_id)
        .cloned()
        .or_else(|| first_user_text.clone())
        .unwrap_or_else(|| format!("Codex 会话 {short}"));

    let started = started_ms.unwrap_or_else(now_ms);
    let last = last_ms.unwrap_or(started);
    let now = now_ms();
    let workspace_id = meta.cwd.as_deref().filter(|cwd| !cwd.trim().is_empty()).map(workspace_id_for);

    let mut session = SessionInfo {
        id: format!("codex:{session_id}"),
        source_session_id: Some(session_id.clone()),
        agent_id: Some("codex".to_string()),
        instance_id: None,
        workspace_id,
        title,
        source_format: "codex-rollout-jsonl".to_string(),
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
        workspace_cwd: meta.cwd.clone(),
    };

    let mut evidence = vec![format!("rollout 文件：{}", path.display())];
    if let Some(originator) = &meta.originator {
        evidence.push(format!("originator: {originator}"));
    }
    if let Some(source) = &meta.source {
        evidence.push(format!("source: {source}"));
    }
    if let Some(cli_version) = &meta.cli_version {
        evidence.push(format!("cli_version: {cli_version}"));
    }
    mark_attributed(&mut session, "Codex", evidence);

    Some((session, meta.cli_version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-codex-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    #[test]
    fn parses_codex_rollout_into_session() {
        let home = temp_home("parse");
        let codex_dir = home.join(".codex");
        fs::create_dir_all(codex_dir.join("sessions/2026/12/24")).expect("mkdir sessions");
        fs::write(
            codex_dir.join("session_index.jsonl"),
            "{\"id\":\"01a2-test\",\"thread_name\":\"测试会话标题\",\"updated_at\":\"2026-12-24T15:33:00Z\"}\n",
        )
        .expect("write index");

        let lines = [
            "{\"timestamp\":\"2026-12-24T15:32:41.356Z\",\"ordinal\":0,\"type\":\"session_meta\",\"payload\":{\"session_id\":\"01a2-test\",\"id\":\"01a2-test\",\"timestamp\":\"2026-12-24T15:32:11.331Z\",\"cwd\":\"E:\\\\Work\\\\Demo\",\"originator\":\"Codex Desktop\",\"cli_version\":\"0.154.0\",\"source\":\"vscode\"}}",
            "{\"timestamp\":\"2026-12-24T15:32:42.643Z\",\"ordinal\":1,\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"id\":\"m1\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"<environment_context>\\n  <cwd>E:\\\\Work\\\\Demo</cwd>\\n</environment_context>\"}]}}",
            "{\"timestamp\":\"2026-12-24T15:32:42.690Z\",\"ordinal\":2,\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"id\":\"m2\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"你好，帮我看看\\n测试\"}]}}",
            "{\"timestamp\":\"2026-12-24T15:32:45.000Z\",\"ordinal\":3,\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"id\":\"m3\",\"role\":\"assistant\",\"content\":[{\"type\":\"output_text\",\"text\":\"好的，已查看\"}]}}",
            "{\"timestamp\":\"2026-12-24T15:32:59.689Z\",\"ordinal\":4,\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":{\"total_tokens\":12345}}}}",
        ];
        fs::write(
            codex_dir.join("sessions/2026/12/24/rollout-2026-12-24T15-32-11-01a2-test.jsonl"),
            lines.join("\n") + "\n",
        )
        .expect("write rollout");

        let result = scan(&home);
        assert_eq!(result.sessions.len(), 1);
        let session = &result.sessions[0];
        assert_eq!(session.id, "codex:01a2-test");
        assert_eq!(session.source_session_id.as_deref(), Some("01a2-test"));
        assert_eq!(session.agent_id.as_deref(), Some("codex"));
        assert_eq!(session.title, "测试会话标题");
        assert_eq!(session.source_format, "codex-rollout-jsonl");
        assert_eq!(
            session.workspace_id.as_deref(),
            Some(super::workspace_id_for("E:\\Work\\Demo").as_str())
        );
        // Wrapper message is skipped; real user + assistant messages counted.
        assert_eq!(session.message_count, 2);
        assert_eq!(session.messages.len(), 2);
        assert_eq!(session.messages[0].excerpt, "你好，帮我看看 测试");
        assert_eq!(session.messages[1].excerpt, "好的，已查看");
        assert_eq!(session.last_message_preview.as_deref(), Some("好的，已查看"));
        assert_eq!(session.token_count, Some(12345));
        assert!(session.attribution_evidence.iter().any(|item| item.contains("originator: Codex Desktop")));
        assert!(result.adapter.detected);
        assert!(result.adapter.client_versions.contains(&"0.154.0".to_string()));
        assert_eq!(result.adapter.session_count, 1);

        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn adapter_is_disabled_without_codex_directory() {
        let home = temp_home("missing");
        let result = scan(&home);
        assert!(!result.adapter.detected);
        assert!(result.sessions.is_empty());
        fs::remove_dir_all(&home).ok();
    }
}
