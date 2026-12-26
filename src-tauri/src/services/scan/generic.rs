//! Best-effort generic transcript parser used by adapters that have no
//! fixed schema (Doubao local chat folders, user-registered custom agents).
//!
//! Supports JSON Lines, JSON documents (message arrays / `{messages: [...]}`)
//! and plain text. Only extracts what is really present in the file — nothing
//! is invented; files without recognizable messages yield an empty list.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use crate::services::scan::{excerpt, iso_to_ms, strip_system_reminders};

const MAX_MESSAGES: usize = 60;
const MAX_LINE_CHARS: usize = 4_000_000;

#[derive(Debug, Clone)]
pub struct GenericMessage {
    pub role: String,
    pub text: String,
    pub timestamp_ms: Option<i64>,
}

fn map_role(raw: &str) -> Option<String> {
    let lower = raw.trim().to_lowercase();
    match lower.as_str() {
        "user" | "human" | "me" => Some("user".to_string()),
        "assistant" | "ai" | "bot" | "model" | "gpt" => Some("assistant".to_string()),
        "system" | "developer" => Some("system".to_string()),
        "tool" | "function" | "tool_result" => Some("tool".to_string()),
        _ => None,
    }
}

fn string_or_array_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            let mut parts: Vec<String> = Vec::new();
            for item in items {
                match item {
                    Value::String(text) => parts.push(text.clone()),
                    Value::Object(_) => {
                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                            parts.push(text.to_string());
                        } else if let Some(text) = item.get("content").and_then(Value::as_str) {
                            parts.push(text.to_string());
                        }
                    }
                    _ => {}
                }
            }
            parts.join("\n")
        }
        _ => String::new(),
    }
}

fn timestamp_of(value: &Value) -> Option<i64> {
    for key in ["timestamp", "created_at", "createdAt", "time", "ts", "date"] {
        let Some(field) = value.get(key) else { continue };
        if let Some(text) = field.as_str() {
            if let Some(ms) = iso_to_ms(text) {
                return Some(ms);
            }
            if let Ok(number) = text.parse::<i64>() {
                return Some(if number < 10_000_000_000 { number * 1000 } else { number });
            }
        } else if let Some(number) = field.as_i64() {
            return Some(if number < 10_000_000_000 { number * 1000 } else { number });
        }
    }
    None
}

/// Extracts one message from an arbitrary JSON value, when it looks like one.
fn message_from_value(value: &Value) -> Option<GenericMessage> {
    let object = value.as_object()?;
    let message = object.get("message").and_then(Value::as_object);
    let role_raw = object
        .get("role")
        .and_then(Value::as_str)
        .or_else(|| message.and_then(|m| m.get("role")).and_then(Value::as_str))
        .or_else(|| object.get("author").and_then(Value::as_str))
        .or_else(|| object.get("sender").and_then(Value::as_str))
        .or_else(|| object.get("from").and_then(Value::as_str))
        .or_else(|| object.get("type").and_then(Value::as_str))?;
    let role = map_role(role_raw)?;

    let text = object
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| object.get("content").map(string_or_array_text))
        .or_else(|| message.and_then(|m| m.get("content")).map(string_or_array_text))
        .unwrap_or_default();
    let text = if role == "user" {
        strip_system_reminders(&text)
    } else {
        text.trim().to_string()
    };
    if text.trim().is_empty() {
        return None;
    }
    Some(GenericMessage {
        role,
        text: excerpt(&text, 280),
        timestamp_ms: timestamp_of(value),
    })
}

fn collect_from_json(value: &Value, out: &mut Vec<GenericMessage>) {
    if out.len() >= MAX_MESSAGES {
        return;
    }
    match value {
        Value::Array(items) => {
            for item in items {
                collect_from_json(item, out);
                if out.len() >= MAX_MESSAGES {
                    break;
                }
            }
        }
        Value::Object(_) => {
            if let Some(message) = message_from_value(value) {
                out.push(message);
                return;
            }
            for key in ["messages", "conversation", "history", "chat", "items", "data", "records"] {
                if let Some(child) = value.get(key).filter(|child| child.is_array() || child.is_object()) {
                    collect_from_json(child, out);
                    if out.len() >= MAX_MESSAGES {
                        break;
                    }
                }
            }
        }
        _ => {}
    }
}

/// Parses a transcript file. Returns the recognized messages (possibly empty).
pub fn parse_transcript(path: &Path) -> Vec<GenericMessage> {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "jsonl" | "ndjson" => parse_jsonl(path),
        "json" => parse_json_document(path),
        _ => parse_plain_text(path),
    }
}

fn parse_jsonl(path: &Path) -> Vec<GenericMessage> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut out: Vec<GenericMessage> = Vec::new();
    for line in reader.lines().map_while(Result::ok) {
        if out.len() >= MAX_MESSAGES {
            break;
        }
        if line.len() > MAX_LINE_CHARS {
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        collect_from_json(&value, &mut out);
    }
    out
}

fn parse_json_document(path: &Path) -> Vec<GenericMessage> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    if text.len() > 32 * 1024 * 1024 {
        return Vec::new();
    }
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_from_json(&value, &mut out);
    out
}

fn parse_plain_text(path: &Path) -> Vec<GenericMessage> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let mut out: Vec<GenericMessage> = Vec::new();
    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (role, text) = if let Some(rest) = trimmed.strip_prefix("User:").or_else(|| trimmed.strip_prefix("用户：")).or_else(|| trimmed.strip_prefix("用户:")) {
            ("user", rest.trim())
        } else if let Some(rest) = trimmed
            .strip_prefix("Assistant:")
            .or_else(|| trimmed.strip_prefix("AI:"))
            .or_else(|| trimmed.strip_prefix("助手："))
            .or_else(|| trimmed.strip_prefix("助手:"))
        {
            ("assistant", rest.trim())
        } else {
            ("document", trimmed)
        };
        if text.is_empty() {
            continue;
        }
        out.push(GenericMessage {
            role: role.to_string(),
            text: excerpt(text, 280),
            timestamp_ms: None,
        });
        if out.len() >= MAX_MESSAGES {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_file(name: &str, content: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aster-generic-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join(name);
        fs::write(&path, content).expect("write");
        path
    }

    #[test]
    fn parses_openai_style_jsonl() {
        let path = temp_file(
            "chat.jsonl",
            "{\"role\":\"user\",\"content\":\"你好\",\"timestamp\":\"2026-12-20T10:00:00Z\"}\n{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"你好，有什么可以帮你？\"}]}\n{\"role\":\"tool\",\"content\":\"ignored\"}\nnot-json\n",
        );
        let messages = parse_transcript(&path);
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0].role, "user");
        assert_eq!(messages[0].text, "你好");
        assert!(messages[0].timestamp_ms.is_some());
        assert_eq!(messages[1].role, "assistant");
        assert!(messages[1].text.contains("有什么可以帮你"));
        assert_eq!(messages[2].role, "tool");
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn parses_anthropic_style_message_array() {
        let path = temp_file(
            "chat.json",
            "{\"messages\":[{\"message\":{\"role\":\"user\",\"content\":\"帮我写个脚本\"}},{\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"好的\"}]}}]}",
        );
        let messages = parse_transcript(&path);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "user");
        assert_eq!(messages[1].text, "好的");
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn plain_text_without_roles_becomes_document_lines() {
        let path = temp_file("notes.txt", "第一行内容\n\n第二行内容\n");
        let messages = parse_transcript(&path);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "document");
        assert_eq!(messages[0].text, "第一行内容");
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}