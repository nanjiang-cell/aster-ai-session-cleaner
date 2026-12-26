//! Real local-environment scanner (read-only).
//!
//! Discovers AI agent products that have local data on this machine and
//! parses their session files read-only. No file is ever modified, renamed or
//! deleted; nothing is written outside Aster's own data folder.
//!
//! Supported sources (detected on demand):
//! * Codex — `~/.codex/sessions/**/rollout-*.jsonl` (+ `session_index.jsonl` titles)
//! * DeepSeek Harness — `~/.dsh/storages/session_projcache/sessions/session-*.json`
//! * WorkBuddy — `~/.workbuddy/projects/<workspace>/<session>.jsonl`
//! * Claude Code — `~/.claude/projects/<project>/<session-uuid>.jsonl`
//! * 豆包 — `%LOCALAPPDATA%\Doubao\User Data\Default\.doubao\agent_mode\workspace\.sessions\<id>\`
//!   (`agents/*/system/assignment.md` + `trajectory.jsonl`)，另兼容 `~/Doubao/chats/<date>/<chat-folder>/`
//! * 自定义 AI — user-registered data folders (generic parser)

pub mod claude_code;
pub mod codex;
pub mod doubao;
pub mod dsh;
pub mod generic;
pub mod logos;
pub mod processes;
pub mod workbuddy;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::models::domain::{
    AgentActivityState, AttributionSource, SessionAttribution, SessionContentSupport,
    SessionRecognitionStatus, SessionSourceStatus, SessionStatus, WorkspaceLinkSource,
};
use crate::models::environment::{AdapterDetection, ArtifactInfo, InstanceInfo, SessionInfo};
use crate::utils::checksum::fnv1a64_hex;
use crate::utils::time::now_iso8601;

/// Raw result of one scan (before database overrides are applied).
pub struct BaseScan {
    pub scanned_at: String,
    pub sessions: Vec<SessionInfo>,
    pub instances: Vec<InstanceInfo>,
    pub adapters: Vec<AdapterDetection>,
    /// Detected workspaces (id, name, path, accessible).
    pub workspaces: Vec<WorkspaceSeed>,
    /// Agent product logos extracted from their own executables (id → data URL).
    pub logos: HashMap<String, String>,
    /// Product ids detected as installed (even without sessions/instances).
    pub installed: Vec<String>,
    /// Session artifacts detected once per full scan (walking workspace
    /// folders is expensive — snapshot composition reuses this cached list
    /// and only prunes entries when files/sessions are removed).
    pub artifacts: Vec<ArtifactInfo>,
}

/// Workspace without derived counts.
pub struct WorkspaceSeed {
    pub id: String,
    pub name: String,
    pub path: String,
    pub path_accessible: bool,
}

/// Product definitions known to the scanner.
pub struct ProductDef {
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    pub icon_key: &'static str,
    pub adapter_id: &'static str,
    pub description: &'static str,
}

pub const PRODUCTS: &[ProductDef] = &[
    ProductDef {
        id: "codex",
        name: "ChatGPT",
        vendor: "OpenAI",
        icon_key: "terminal",
        adapter_id: "codex",
        description: "ChatGPT 桌面客户端（OpenAI Codex）本地会话，只读解析 rollout 文件",
    },
    ProductDef {
        id: "doubao",
        name: "豆包",
        vendor: "字节跳动",
        icon_key: "chat",
        adapter_id: "doubao",
        description: "豆包桌面客户端：只读解析 Agent 会话目录（assignment.md / trajectory.jsonl）与 ~/Doubao/chats 文本会话目录",
    },
    ProductDef {
        id: "claude-code",
        name: "Claude Code",
        vendor: "Anthropic",
        icon_key: "terminal",
        adapter_id: "claude-code",
        description: "Claude Code 本地会话：只读解析 ~/.claude/projects 下的 jsonl 会话记录",
    },
    ProductDef {
        id: "dsh",
        name: "DeepSeek Harness",
        vendor: "DeepSeek",
        icon_key: "chat",
        adapter_id: "dsh",
        description: "DeepSeek Harness 本地会话索引",
    },
    ProductDef {
        id: "workbuddy",
        name: "WorkBuddy",
        vendor: "WorkBuddy",
        icon_key: "batch",
        adapter_id: "workbuddy",
        description: "WorkBuddy 本地会话文件（只读解析 jsonl）",
    },
];

pub fn product(id: &str) -> Option<&'static ProductDef> {
    PRODUCTS.iter().find(|p| p.id == id)
}

/// Home directory of the current user.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Runs the full scan: every adapter + process instances.
pub fn collect() -> BaseScan {
    let Some(home) = home_dir() else {
        return BaseScan {
            scanned_at: now_iso8601(),
            sessions: Vec::new(),
            instances: Vec::new(),
            adapters: Vec::new(),
            workspaces: Vec::new(),
            logos: HashMap::new(),
            installed: Vec::new(),
            artifacts: Vec::new(),
        };
    };

    let mut sessions: Vec<SessionInfo> = Vec::new();
    let mut adapters: Vec<AdapterDetection> = Vec::new();

    let codex_result = codex::scan(&home);
    sessions.extend(codex_result.sessions);
    adapters.push(codex_result.adapter);

    let workbuddy_result = workbuddy::scan(&home);
    sessions.extend(workbuddy_result.sessions);
    adapters.push(workbuddy_result.adapter);

    let dsh_result = dsh::scan(&home);
    sessions.extend(dsh_result.sessions);
    adapters.push(dsh_result.adapter);

    let claude_result = claude_code::scan(&home);
    sessions.extend(claude_result.sessions);
    adapters.push(claude_result.adapter);

    // De-duplicate by (sourceFormat, sourceSessionId). Never by title or time.
    dedupe_sessions(&mut sessions);

    sessions.sort_by(|a, b| b.last_activity_at.cmp(&a.last_activity_at));

    // Workspaces derived from the session working directories.
    let mut workspace_map: HashMap<String, WorkspaceSeed> = HashMap::new();
    for session in &sessions {
        if let (Some(id), Some(cwd)) = (&session.workspace_id, &session.workspace_cwd) {
            workspace_map.entry(id.clone()).or_insert_with(|| {
                let path = cwd.trim().trim_end_matches(['\\', '/']).to_string();
                WorkspaceSeed {
                    id: id.clone(),
                    name: workspace_name(&path),
                    path_accessible: Path::new(&path).is_dir(),
                    path,
                }
            });
        }
    }

    // Running process instances.
    let process_entries = processes::scan();
    let instances = build_instances(&process_entries);

    // Installed AI products (by their own executables) + their real logos.
    let installed_exes = logos::installed_products(&instances);
    let logos_map = logos::collect(&instances, &installed_exes);
    let installed: Vec<String> = installed_exes.iter().map(|(id, _)| id.clone()).collect();

    // 豆包 adapter: installed client + agent_mode 会话目录（优先）+ `~/Doubao/chats` 文本目录。
    let doubao_exe = installed_exes
        .iter()
        .find(|(id, _)| id == "doubao")
        .map(|(_, exe)| exe.clone());
    let doubao_result = doubao::scan(&home, doubao_exe.as_deref());
    sessions.extend(doubao_result.sessions);
    adapters.push(doubao_result.adapter);

    let mut base = BaseScan {
        scanned_at: now_iso8601(),
        sessions,
        instances,
        adapters,
        workspaces: workspace_map.into_values().collect(),
        logos: logos_map,
        installed,
        artifacts: Vec::new(),
    };
    // Detect artifacts once, right after the scan; snapshot composition and
    // delete/purge flows then reuse this list instead of re-walking the
    // workspace folders every time.
    base.artifacts = crate::services::snapshot::detect_session_artifacts(&base);
    base
}

pub fn workspace_id_for(path: &str) -> String {
    let normalized = normalize_path(path);
    format!("ws-{}", &fnv1a64_hex(normalized.as_bytes())[..12])
}

/// De-duplicates sessions by `(sourceFormat, sourceSessionId)`. Sessions
/// without a source session id are kept as-is; titles and times are never
/// used for de-duplication.
pub fn dedupe_sessions(sessions: &mut Vec<SessionInfo>) {
    let mut seen: HashMap<String, ()> = HashMap::new();
    sessions.retain(|session| match &session.source_session_id {
        Some(source_id) => {
            let key = format!("{}::{}", session.source_format, source_id);
            if seen.contains_key(&key) {
                false
            } else {
                seen.insert(key, ());
                true
            }
        }
        None => true,
    });
}

pub fn normalize_path(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    trimmed.replace('/', "\\").to_lowercase()
}

pub fn workspace_name(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    let replaced = trimmed.replace('/', "\\");
    let name = replaced.rsplit('\\').next().unwrap_or("");
    if name.is_empty() || name.ends_with(':') {
        replaced
    } else {
        name.to_string()
    }
}

/// ISO-8601 (UTC) from Unix milliseconds.
pub fn ms_to_iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_else(now_iso8601)
}

/// Parses an ISO-8601 timestamp to Unix milliseconds.
pub fn iso_to_ms(iso: &str) -> Option<i64> {
    let trimmed = iso.trim();
    chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|dt| dt.timestamp_millis())
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S")
                .ok()
                .map(|naive| naive.and_utc().timestamp_millis())
        })
}

/// Session status derived from the last activity timestamp (never fabricated).
pub fn status_for(last_activity_ms: i64, now_ms: i64) -> SessionStatus {
    let age = now_ms - last_activity_ms;
    if age <= 15 * 60 * 1000 {
        SessionStatus::Active
    } else if age <= 2 * 60 * 60 * 1000 {
        SessionStatus::Idle
    } else {
        SessionStatus::Ended
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Collapses whitespace and truncates to `max_chars` (character-safe).
pub fn excerpt(text: &str, max_chars: usize) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        let mut out: String = collapsed.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

/// Extracts a JSON string value for `"key":"..."` quickly without full parsing.
pub fn quick_string_field(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('b') => out.push('\u{0008}'),
                Some('f') => out.push('\u{000C}'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                        if let Some(c) = char::from_u32(code) {
                            out.push(c);
                        }
                    }
                }
                Some(other) => out.push(other),
                None => break,
            },
            '"' => return Some(out),
            _ => out.push(ch),
        }
    }
    None
}

/// Extracts a numeric JSON field (`"key":123`) without full parsing.
pub fn quick_number_field(line: &str, key: &str) -> Option<i64> {
    let needle = format!("\"{key}\":");
    let mut search = line;
    let mut offset = 0usize;
    loop {
        let pos = search.find(&needle)?;
        let after_key = offset + pos + needle.len();
        let rest = &line[after_key..];
        // Skip whitespace; if it is not a digit, look for the next occurrence.
        let trimmed = rest.trim_start();
        if trimmed.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
            let digits: String = trimmed
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '-')
                .collect();
            return digits.parse().ok();
        }
        offset = after_key;
        search = rest;
    }
}

/// Collects text from a Codex/WorkBuddy-style `content` array.
pub fn content_text(payload: &Value) -> String {
    let Some(content) = payload.get("content") else {
        return String::new();
    };
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(items) = content.as_array() {
        for item in items {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                parts.push(text.to_string());
            }
        }
    }
    parts.join("\n")
}

/// Removes `<system-reminder ...>...</system-reminder>` blocks embedded in
/// user messages by some clients (pure wrapper text, not user content).
pub fn strip_system_reminders(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<system-reminder") {
        out.push_str(&rest[..start]);
        if let Some(end_rel) = rest[start..].find("</system-reminder>") {
            let end = start + end_rel + "</system-reminder>".len();
            rest = &rest[end..];
        } else {
            return out.trim().to_string();
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

/// Skips Codex context wrapper messages (`<environment_context>` etc.).
pub fn is_codex_wrapper(text: &str) -> bool {
    let trimmed = text.trim_start();
    for prefix in [
        "<environment_context",
        "<app-context",
        "<external_codex_apps",
        "<permissions",
        "<collaboration_mode",
        "<turn_aborted",
        "<user_instructions",
        "<INSTRUCTIONS",
    ] {
        if trimmed.starts_with(prefix) {
            return true;
        }
    }
    false
}

fn build_instances(entries: &[processes::ProcessEntry]) -> Vec<InstanceInfo> {
    let mut instances = Vec::new();
    for entry in entries {
        let Some(agent_id) = product_for_process(&entry.name) else {
            continue;
        };
        let started_ms = entry.started_at_ms.unwrap_or_else(now_ms);
        let started_at = ms_to_iso(started_ms);
        let instance_id = format!("{agent_id}-{}-{started_ms}", entry.pid);
        let is_foreground = entry.is_foreground;
        let state = if is_foreground {
            AgentActivityState::Foreground
        } else {
            AgentActivityState::Background
        };
        let state_reason = if is_foreground {
            "检测到运行中的进程，且窗口位于前台".to_string()
        } else {
            "检测到运行中的进程（后台窗口）".to_string()
        };
        instances.push(InstanceInfo {
            instance_id,
            agent_id: agent_id.to_string(),
            pid: entry.pid,
            started_at: started_at.clone(),
            ended_at: None,
            is_foreground,
            executable_path: entry.exe_path.clone(),
            window_title: entry.window_title.clone(),
            state,
            state_reason,
            last_activity_at: Some(started_at),
        });
    }
    instances
}

fn product_for_process(process_name: &str) -> Option<&'static str> {
    let raw = process_name.to_lowercase();
    let lower = raw.strip_suffix(".exe").unwrap_or(&raw);
    // Helper / updater / proxy subprocesses are not agent instances.
    const IGNORE: [&str; 8] = [
        "computer-use",
        "command-runner",
        "sandbox",
        "update",
        "uninstall",
        "share-target",
        "linkrouter",
        "proxy",
    ];
    if IGNORE.iter().any(|fragment| lower.contains(fragment)) {
        return None;
    }
    // The OpenAI client is the packaged ChatGPT app (process `ChatGPT.exe`)
    // whose session data lives in ~/.codex — same product ("codex").
    if lower.contains("chatgpt") || lower.contains("codex") {
        return Some("codex");
    }
    if lower == "deepseek harness" || lower == "deepseek-harness" || lower == "dsh" {
        return Some("dsh");
    }
    if lower.contains("workbuddy") {
        return Some("workbuddy");
    }
    if lower.contains("doubao") {
        return Some("doubao");
    }
    if lower == "claude" || lower == "claude code" || lower == "claude-code" {
        return Some("claude-code");
    }
    None
}

/// Recursively collects files matching `predicate` under `dir`.
pub fn walk_files(dir: &Path, predicate: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, predicate, out);
        } else if predicate(&path) {
            out.push(path);
        }
    }
}

/// Fills the shared attribution fields for an adapter-discovered session.
pub fn mark_attributed(session: &mut SessionInfo, format_label: &str, evidence: Vec<String>) {
    session.attribution = SessionAttribution::Attributed;
    session.attribution_source = AttributionSource::Adapter;
    session.attribution_confidence = 1.0;
    session.workspace_source = if session.workspace_id.is_some() {
        WorkspaceLinkSource::Metadata
    } else {
        WorkspaceLinkSource::Unknown
    };
    session.source_status = SessionSourceStatus::Available;
    session.content_support = SessionContentSupport::Supported;
    session.recognition_status = SessionRecognitionStatus::Recognized;
    session.recognition_reason = String::new();
    let mut all = vec![format!("由 {format_label} 适配器只读解析")];
    all.extend(evidence);
    session.attribution_evidence = all;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excerpt_collapses_whitespace_and_truncates() {
        assert_eq!(excerpt("  hello\n\tworld  ", 20), "hello world");
        let long = "一二三四五六七八九十".repeat(4);
        let cut = excerpt(&long, 10);
        assert_eq!(cut.chars().count(), 11);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn workspace_helpers_are_deterministic() {
        let a = workspace_id_for("E:\\X\\Desktop\\AI-Out put\\output");
        let b = workspace_id_for("e:/x/desktop/ai-out put/output/");
        assert_eq!(a, b);
        assert!(a.starts_with("ws-"));
        assert_eq!(workspace_name("E:\\X\\Desktop\\AI-Out put\\output"), "output");
    }

    #[test]
    fn status_thresholds() {
        let now = 1_000_000_000_000i64;
        assert_eq!(status_for(now - 60_000, now), SessionStatus::Active);
        assert_eq!(status_for(now - 30 * 60_000, now), SessionStatus::Idle);
        assert_eq!(status_for(now - 5 * 3600_000, now), SessionStatus::Ended);
    }

    #[test]
    fn quick_string_field_parses_escaped_json() {
        let line = r#"{"timestamp":"2026-12-24T15:32:41.356Z","title":"a \"b\" c"}"#;
        assert_eq!(
            quick_string_field(line, "timestamp").as_deref(),
            Some("2026-12-24T15:32:41.356Z")
        );
        assert_eq!(quick_string_field(line, "title").as_deref(), Some("a \"b\" c"));
        assert_eq!(quick_string_field(line, "missing"), None);
    }

    #[test]
    fn strips_system_reminder_blocks() {
        let text = "<system-reminder data-role=\"user-context\">\nfoo\n</system-reminder>真正的提问";
        assert_eq!(strip_system_reminders(text), "真正的提问");
    }

    #[test]
    fn codex_wrapper_detection() {
        assert!(is_codex_wrapper("<environment_context>\n  <cwd>x</cwd>\n</environment_context>"));
        assert!(!is_codex_wrapper("帮我看下这个报错"));
    }

    #[test]
    fn process_names_map_to_products() {
        assert_eq!(product_for_process("DeepSeek Harness.exe"), Some("dsh"));
        assert_eq!(product_for_process("codex.exe"), Some("codex"));
        assert_eq!(product_for_process("Codex Desktop.exe"), Some("codex"));
        assert_eq!(product_for_process("WorkBuddy.exe"), Some("workbuddy"));
        assert_eq!(product_for_process("claude.exe"), Some("claude-code"));
        assert_eq!(product_for_process("explorer.exe"), None);
    }

    #[test]
    fn dedupe_uses_source_identity_not_title() {
        use crate::models::environment::SessionInfo;
        let mut session = SessionInfo {
            id: "codex:a".to_string(),
            source_session_id: Some("same-id".to_string()),
            agent_id: Some("codex".to_string()),
            instance_id: None,
            workspace_id: None,
            title: "标题".to_string(),
            source_format: "codex-rollout-jsonl".to_string(),
            source_path: None,
            source_status: SessionSourceStatus::Available,
            source_status_reason: String::new(),
            content_support: SessionContentSupport::Supported,
            last_message_preview: None,
            started_at: "2026-06-10T08:00:00.000Z".to_string(),
            last_activity_at: "2026-06-10T08:05:00.000Z".to_string(),
            message_count: 0,
            token_count: None,
            tags: Vec::new(),
            is_favorite: false,
            status: SessionStatus::Active,
            attribution: SessionAttribution::Attributed,
            attribution_source: AttributionSource::Adapter,
            attribution_confidence: 1.0,
            attribution_evidence: Vec::new(),
            workspace_source: WorkspaceLinkSource::Unknown,
            recognition_status: SessionRecognitionStatus::Recognized,
            recognition_reason: String::new(),
            messages: Vec::new(),
            workspace_cwd: None,
        };
        let original = session.clone();
        let mut duplicate = session.clone();
        duplicate.id = "codex:b".to_string();
        let mut same_title_other_id = session.clone();
        same_title_other_id.id = "codex:c".to_string();
        same_title_other_id.source_session_id = Some("other-id".to_string());
        session.id = "codex:0".to_string();
        let mut sessions = vec![session, duplicate, same_title_other_id, original];
        dedupe_sessions(&mut sessions);
        let ids: Vec<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
        // First "codex:0" kept, duplicate of same source id dropped, same-title
        // session with another source id kept, second exact id also kept
        // (id-level dedupe is the database's job; source-level is ours).
        assert!(ids.contains(&"codex:0"));
        assert!(!ids.contains(&"codex:b"));
        assert!(ids.contains(&"codex:c"));
    }
}
