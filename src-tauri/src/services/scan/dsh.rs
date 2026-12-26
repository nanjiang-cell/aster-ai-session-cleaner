//! DeepSeek Harness (DSH) session adapter — read-only.
//!
//! Source: `~/.dsh/storages/session_projcache/sessions/session-<uuid>.json`
//! (DSH's own per-session project cache). It carries the session title, the
//! working directory, creation time, last prompt time, token totals and a
//! per-turn outline (prompt + response excerpts). The raw zstd event log is
//! NOT decoded. Nothing is written to the DSH folders.

use std::path::Path;

use serde_json::Value;

use crate::models::environment::{AdapterDetection, MessageInfo, SessionInfo};

use super::{
    excerpt, mark_attributed, ms_to_iso, now_ms, status_for, workspace_id_for,
};

const MAX_PREVIEWS: usize = 60;
const MAX_TURNS: usize = 30;

pub struct DshResult {
    pub sessions: Vec<SessionInfo>,
    pub adapter: AdapterDetection,
}

pub fn scan(home: &Path) -> DshResult {
    let cache_dir = home
        .join(".dsh")
        .join("storages")
        .join("session_projcache")
        .join("sessions");
    let session_dir = home.join(".dsh").join("sessions");

    let mut sessions = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&cache_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with("session-") || path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Some(session) = parse_cache_file(&path) {
                sessions.push(session);
            }
        }
    }

    let detected = cache_dir.is_dir() || session_dir.is_dir();
    let session_count = sessions.len();
    let adapter = AdapterDetection {
        id: "dsh".to_string(),
        name: "DeepSeek Harness".to_string(),
        description: if detected {
            format!(
                "已检测到 DeepSeek Harness 数据目录：{}（{session_count} 个会话，读取会话索引缓存）",
                cache_dir.display()
            )
        } else {
            format!("未检测到 {}（需要安装并使用过 DeepSeek Harness）", cache_dir.display())
        },
        status: if detected { "available" } else { "disabled" }.to_string(),
        client_versions: Vec::new(),
        root_path: detected.then(|| cache_dir.to_string_lossy().to_string()),
        session_count,
        detected,
    };

    DshResult { sessions, adapter }
}

fn parse_cache_file(path: &Path) -> Option<SessionInfo> {
    let raw = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let rows = &value["record"]["rows"];

    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let uuid = stem.strip_prefix("session-").unwrap_or(stem).to_string();
    if uuid.is_empty() {
        return None;
    }
    let short: String = uuid.chars().take(8).collect();

    let cwd = value["record"]["identity"]["cwd"]
        .as_str()
        .or_else(|| rows["workingDirectory"]["val"].as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let created_ms = value["record"]["identity"]["createdAt"]
        .as_i64()
        .or_else(|| rows["titleInput"]["val"]["first"]["createdAt"].as_i64())
        .unwrap_or_else(now_ms);
    let file_modified_ms = std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64);
    let last_ms = rows["sessionListMetadata"]["val"]["lastPromptAt"]
        .as_i64()
        .or(file_modified_ms)
        .unwrap_or(created_ms)
        .max(created_ms);

    let title = rows["title"]["val"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let first_prompt = rows["titleInput"]["val"]["first"]["text"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let turns = rows["turnOutline"]["val"]["turns"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let turn_count = turns.len().min(MAX_TURNS);
    let total_messages: usize = turns
        .iter()
        .take(turn_count)
        .map(|turn| {
            let mut count = 0;
            if turn.get("prompt").and_then(Value::as_str).map(|s| !s.trim().is_empty()).unwrap_or(false) {
                count += 1;
            }
            if turn.get("response").and_then(Value::as_str).map(|s| !s.trim().is_empty()).unwrap_or(false) {
                count += 1;
            }
            count
        })
        .sum();

    let mut messages: Vec<MessageInfo> = Vec::new();
    let mut message_count: i64 = 0;
    let mut last_preview: Option<String> = None;
    let mut index = 0usize;
    for turn in turns.iter().take(turn_count) {
        let prompt = turn.get("prompt").and_then(Value::as_str).unwrap_or("").trim();
        let response = turn.get("response").and_then(Value::as_str).unwrap_or("").trim();
        let entries: Vec<(&str, &str)> = [("user", prompt), ("assistant", response)]
            .into_iter()
            .filter(|(_, text)| !text.is_empty())
            .collect();
        for (role, text) in entries {
            message_count += 1;
            let snippet = excerpt(text, 280);
            last_preview = Some(snippet.clone());
            if messages.len() < MAX_PREVIEWS {
                let position = if total_messages <= 1 {
                    index
                } else {
                    index
                };
                let total_denominator = total_messages.max(1) as i64;
                let stamp = created_ms
                    + (last_ms - created_ms) * position as i64 / (total_denominator - 1).max(1);
                messages.push(MessageInfo {
                    id: format!("msg-{}", messages.len() + 1),
                    sequence: messages.len() as i64 + 1,
                    role: role.to_string(),
                    created_at: ms_to_iso(stamp),
                    excerpt: snippet,
                    token_count: None,
                });
            }
            index += 1;
        }
    }

    let totals = &rows["tokenUsage"]["val"]["totals"];
    let token_total = {
        let sum = totals["uncachedInputTokens"].as_i64().unwrap_or(0)
            + totals["outputTokens"].as_i64().unwrap_or(0)
            + totals["cacheReadTokens"].as_i64().unwrap_or(0)
            + totals["cacheWriteTokens"].as_i64().unwrap_or(0);
        if sum > 0 { Some(sum) } else { None }
    };

    let resolved_title = title
        .or_else(|| first_prompt.as_deref().map(|text| excerpt(text, 60)))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| format!("DeepSeek Harness 会话 {short}"));

    let workspace_id = cwd.as_deref().map(workspace_id_for);

    let mut session = SessionInfo {
        id: format!("dsh:{uuid}"),
        source_session_id: Some(uuid.clone()),
        agent_id: Some("dsh".to_string()),
        instance_id: None,
        workspace_id,
        title: resolved_title,
        source_format: "dsh-session-cache".to_string(),
        source_path: Some(path.to_string_lossy().to_string()),
        source_status: crate::models::domain::SessionSourceStatus::Available,
        source_status_reason: String::new(),
        content_support: crate::models::domain::SessionContentSupport::Supported,
        last_message_preview: last_preview,
        started_at: ms_to_iso(created_ms),
        last_activity_at: ms_to_iso(last_ms),
        message_count,
        token_count: token_total,
        tags: Vec::new(),
        is_favorite: false,
        status: status_for(last_ms, now_ms()),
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

    mark_attributed(
        &mut session,
        "DeepSeek Harness",
        vec![format!("会话索引缓存：{}", path.display())],
    );
    session.recognition_reason =
        "内容来自 DeepSeek Harness 会话索引缓存（turn outline），未解析原始事件文件".to_string();

    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_home(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-dsh-{name}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp home");
        dir
    }

    #[test]
    fn parses_dsh_session_cache_into_session() {
        let home = temp_home("parse");
        let cache = home.join(".dsh/storages/session_projcache/sessions");
        fs::create_dir_all(&cache).expect("mkdir cache");
        let json = r#"{"version":7,"record":{"identity":{"formatVersion":4,"createdAt":1798267361713,"cwd":"E:\\Work\\Demo"},"rows":{"title":{"ver":1,"seq":2,"val":"DSH 测试会话"},"titleInput":{"ver":1,"seq":2,"val":{"first":{"seq":1,"text":"第一个提示"}}},"sessionListMetadata":{"ver":1,"seq":2,"val":{"lastPromptAt":1798280413397}},"turnOutline":{"ver":1,"seq":2,"val":{"turns":[{"turn":1,"seq":1,"prompt":"第一个提示","response":"第一段回复"},{"turn":2,"seq":2,"prompt":"第二个提示","response":"第二段回复"}]}},"tokenUsage":{"ver":1,"seq":2,"val":{"totals":{"uncachedInputTokens":100,"outputTokens":20,"cacheReadTokens":5,"cacheWriteTokens":0}}}}}}"#;
        fs::write(cache.join("session-4389ad38-d6e7-42de-b878-d2eeb59a9fec.json"), json).expect("write cache");

        let result = scan(&home);
        assert_eq!(result.adapter.session_count, 1);
        let session = &result.sessions[0];
        assert_eq!(session.id, "dsh:4389ad38-d6e7-42de-b878-d2eeb59a9fec");
        assert_eq!(session.agent_id.as_deref(), Some("dsh"));
        assert_eq!(session.title, "DSH 测试会话");
        assert_eq!(
            session.workspace_id.as_deref(),
            Some(super::workspace_id_for("E:\\Work\\Demo").as_str())
        );
        assert_eq!(session.message_count, 4);
        assert_eq!(session.messages.len(), 4);
        assert_eq!(session.messages[0].excerpt, "第一个提示");
        assert_eq!(session.messages[3].excerpt, "第二段回复");
        assert_eq!(session.last_message_preview.as_deref(), Some("第二段回复"));
        assert_eq!(session.token_count, Some(125));
        assert_eq!(session.started_at, super::ms_to_iso(1798267361713));
        assert_eq!(session.last_activity_at, super::ms_to_iso(1798280413397));
        assert_eq!(session.source_format, "dsh-session-cache");
        assert!(result.adapter.detected);

        fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn ignores_invalid_cache_files() {
        let home = temp_home("invalid");
        let cache = home.join(".dsh/storages/session_projcache/sessions");
        fs::create_dir_all(&cache).expect("mkdir cache");
        fs::write(cache.join("session-broken.json"), "{not json").expect("write invalid");
        fs::write(cache.join("other.json"), "{}").expect("write other");
        let result = scan(&home);
        assert!(result.sessions.is_empty());
        assert!(result.adapter.detected);
        fs::remove_dir_all(&home).ok();
    }
}
