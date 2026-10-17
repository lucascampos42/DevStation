use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::Value;

use super::util::truncate;
use super::{export_snapshot, safe_name};
use crate::modules::history::model::{Message, Role, Session, Source, push_text, transcript};

fn root() -> Result<PathBuf> {
    if let Ok(custom) = std::env::var("CODEX_HOME")
        && !custom.trim().is_empty()
    {
        return Ok(PathBuf::from(custom).join("sessions"));
    }
    let home = super::util::home()?;
    Ok(home.join(".codex").join("sessions"))
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, depth: u8) -> Result<()> {
    if depth > 6 {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_files(&path, out, depth + 1)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            out.push(path);
        }
    }
    Ok(())
}

pub fn list() -> Result<Vec<Session>> {
    let root = root()?;
    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    collect_files(&root, &mut files, 0)?;

    let mut out = Vec::new();
    for path in files {
        if let Some(session) = read_session(&path) {
            out.push(session);
        }
    }
    Ok(out)
}

pub fn detail(session: &Session) -> Result<Vec<Message>> {
    let path = find_file(session)?;
    let file = std::fs::File::open(&path).with_context(|| format!("abrir {}", path.display()))?;
    let lines = BufReader::new(file).lines().map_while(|line| line.ok());
    Ok(messages_from_lines(lines))
}

pub fn trash(session: &Session) -> Result<PathBuf> {
    let source = find_file(session)?;
    let messages = detail(session).unwrap_or_default();
    let kept = format!("{}.jsonl", safe_name(&session.id));
    let restore = serde_json::json!({
        "file": { "original": source.to_string_lossy(), "kept": kept },
    });
    let snapshot = export_snapshot(session, &transcript(&messages), &restore)?;

    let dir = super::trash_root()?.join(Source::Codex.key());
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(&kept);

    super::move_file(&source, &target)?;

    Ok(snapshot)
}

fn find_file(session: &Session) -> Result<PathBuf> {
    let root = root()?;
    let mut files = Vec::new();
    if root.exists() {
        collect_files(&root, &mut files, 0)?;
    }
    files
        .into_iter()
        .find(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.ends_with(&session.id))
        })
        .context("arquivo da sessão não encontrado")
}

fn read_session(path: &Path) -> Option<Session> {
    let file = std::fs::File::open(path).ok()?;
    let modified = std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let mut id = stem.to_string();
    let mut project = String::new();
    let lines: Vec<String> = BufReader::new(file)
        .lines()
        .take(400)
        .map_while(|line| line.ok())
        .collect();

    let model = lines
        .iter()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|v| v.get("type").and_then(Value::as_str) == Some("turn_context"))
        .and_then(|v| v.get("payload")?.get("model")?.as_str().map(str::to_string))
        .unwrap_or_default();

    for line in &lines {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) != Some("session_meta") {
            continue;
        }
        let Some(payload) = value.get("payload") else {
            break;
        };
        if let Some(found) = payload.get("id").and_then(Value::as_str) {
            id = found.to_string();
        }
        if let Some(cwd) = payload.get("cwd").and_then(Value::as_str) {
            project = cwd.to_string();
        }
        break;
    }

    let messages = messages_from_lines(lines.into_iter());
    let preview = messages
        .iter()
        .find(|message| message.role == Role::User)
        .map(|message| truncate(&message.text, 120))
        .unwrap_or_default();
    let title = if preview.is_empty() {
        format!("conversa {}", id.chars().take(8).collect::<String>())
    } else {
        preview.clone()
    };

    Some(Session {
        source: Source::Codex,
        title,
        id,
        project,
        updated: modified,
        preview,
        model,
    })
}

/// Codex writes both `event_msg` summaries and raw `response_item` messages for
/// the same turn. Prefer the summaries to avoid showing the turn twice.
fn messages_from_lines(lines: impl Iterator<Item = String>) -> Vec<Message> {
    let mut events = Vec::new();
    let mut responses = Vec::new();

    for line in lines {
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        let Some(payload) = value.get("payload") else {
            continue;
        };

        match kind {
            "event_msg" => match payload.get("type").and_then(Value::as_str).unwrap_or("") {
                "user_message" => push_text(
                    &mut events,
                    Role::User,
                    payload.get("message").and_then(Value::as_str).unwrap_or(""),
                ),
                "agent_message" => push_text(
                    &mut events,
                    Role::Assistant,
                    payload.get("message").and_then(Value::as_str).unwrap_or(""),
                ),
                _ => {}
            },
            "response_item" => match payload.get("type").and_then(Value::as_str).unwrap_or("") {
                "message" => {
                    let role = match payload.get("role").and_then(Value::as_str).unwrap_or("") {
                        "user" => Role::User,
                        "assistant" => Role::Assistant,
                        _ => continue,
                    };
                    let blocks = payload.get("content").and_then(Value::as_array);
                    for block in blocks.into_iter().flatten() {
                        push_text(
                            &mut responses,
                            role,
                            block.get("text").and_then(Value::as_str).unwrap_or(""),
                        );
                    }
                }
                "function_call" => push_text(
                    &mut responses,
                    Role::Tool,
                    payload
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("tool"),
                ),
                _ => {}
            },
            _ => {}
        }
    }

    if events.is_empty() { responses } else { events }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_event_messages_over_response_items() {
        let lines = [
            r#"{"type":"session_meta","payload":{"id":"abc-123","cwd":"/tmp/x"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"hello"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"hi there"}]}}"#,
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"hello"}}"#,
            r#"{"type":"event_msg","payload":{"type":"agent_message","message":"hi there"}}"#,
        ];
        let messages = messages_from_lines(lines.iter().map(|line| line.to_string()));
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, Role::User);
        assert_eq!(messages[0].text, "hello");
        assert_eq!(messages[1].role, Role::Assistant);
        assert_eq!(messages[1].text, "hi there");
    }

    #[test]
    fn falls_back_to_response_items_and_skips_reasoning() {
        let lines = [
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"first"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"reasoning","summary":[]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"one"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"two"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"ignored"}]}}"#,
        ];
        let messages = messages_from_lines(lines.iter().map(|line| line.to_string()));
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, Role::User);
        assert_eq!(messages[0].text, "first");
        assert_eq!(messages[1].role, Role::Assistant);
        assert_eq!(messages[1].text, "one\n\ntwo");
    }
}
