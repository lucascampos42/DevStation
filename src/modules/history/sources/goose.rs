use std::path::PathBuf;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::export_snapshot;
use super::util::truncate;
use crate::modules::history::model::{Message, Role, Session, Source, push_text, transcript};

fn db_path() -> Result<PathBuf> {
    let base = directories::BaseDirs::new().context("diretório home não encontrado")?;
    Ok(base
        .data_dir()
        .join("goose")
        .join("sessions")
        .join("sessions.db"))
}

fn open_read_only() -> Result<Connection> {
    let path = db_path()?;
    Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("abrir {}", path.display()))
}

pub fn list() -> Result<Vec<Session>> {
    if !db_path()?.exists() {
        return Ok(Vec::new());
    }
    let conn = open_read_only()?;
    let mut stmt = conn.prepare(
        "SELECT s.id,
                COALESCE(s.name, ''),
                COALESCE(s.working_dir, ''),
                COALESCE((SELECT MAX(m.created_timestamp)
                            FROM messages m
                           WHERE m.session_id = s.id),
                         CAST(strftime('%s', s.updated_at) AS INTEGER),
                         0) * 1000,
                COALESCE((SELECT json_extract(block.value, '$.text')
                            FROM messages m, json_each(m.content_json) block
                           WHERE m.session_id = s.id
                             AND m.role = 'user'
                             AND json_extract(block.value, '$.type') = 'text'
                           ORDER BY m.id, block.key
                           LIMIT 1), ''),
                COALESCE(json_extract(s.model_config_json, '$.model_name'), '')
           FROM sessions s
          ORDER BY s.updated_at DESC",
    )?;

    let rows = stmt.query_map([], |row| {
        let id: String = row.get(0)?;
        let name: String = row.get(1)?;
        let project: String = row.get(2)?;
        let updated: i64 = row.get(3)?;
        let preview: String = row.get(4)?;
        let model: String = row.get(5).unwrap_or_default();

        let name = name.trim();
        let preview = preview.split_whitespace().collect::<Vec<_>>().join(" ");
        let title = if !name.is_empty() {
            name.to_string()
        } else if preview.is_empty() {
            format!("sessão {}", id.chars().take(8).collect::<String>())
        } else {
            truncate(&preview, 120)
        };

        Ok(Session {
            source: Source::Goose,
            title,
            id,
            project,
            updated,
            preview: truncate(&preview, 120),
            model,
        })
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn detail(session: &Session) -> Result<Vec<Message>> {
    let conn = open_read_only()?;
    let mut stmt = conn.prepare(
        "SELECT role, content_json
           FROM messages
          WHERE session_id = ?1
          ORDER BY id",
    )?;

    let mut rows = stmt.query([&session.id])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let role: String = row.get(0)?;
        let content: String = row.get(1)?;
        let role = match role.as_str() {
            "user" => Role::User,
            "assistant" => Role::Assistant,
            _ => continue,
        };
        collect_blocks(&mut out, role, &content);
    }
    Ok(out)
}

pub fn trash(session: &Session) -> Result<PathBuf> {
    let messages = detail(session).unwrap_or_default();
    let path = db_path()?;
    let conn = Connection::open(&path)?;
    let mut tables = Vec::new();
    for (table, filter) in [("sessions", "id = ?1"), ("messages", "session_id = ?1")] {
        let rows = super::dump_rows(&conn, table, filter, &session.id)?;
        tables.push(serde_json::json!({ "table": table, "rows": rows }));
    }
    super::dump_children(&conn, "sessions", &session.id, &mut tables)?;
    let restore = serde_json::json!({ "db": path.to_string_lossy(), "rows": tables });
    let snapshot = export_snapshot(session, &transcript(&messages), &restore)?;

    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM messages WHERE session_id = ?1", [&session.id])?;
    tx.execute("DELETE FROM sessions WHERE id = ?1", [&session.id])?;
    tx.commit()?;

    Ok(snapshot)
}

fn collect_blocks(out: &mut Vec<Message>, role: Role, content: &str) {
    let Ok(value) = serde_json::from_str::<Value>(content) else {
        return;
    };
    let Some(blocks) = value.as_array() else {
        return;
    };

    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => push_text(
                out,
                role,
                block.get("text").and_then(Value::as_str).unwrap_or(""),
            ),
            Some("toolRequest") => push_text(
                out,
                Role::Tool,
                block
                    .pointer("/toolCall/value/name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool"),
            ),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text_and_tool_names_but_skips_thinking() {
        let content = r#"[
            {"type":"thinking","thinking":"internal"},
            {"type":"text","text":"hello"},
            {"type":"toolRequest","toolCall":{"value":{"name":"shell","arguments":{}}}},
            {"type":"toolResponse","toolResult":{"value":{}}}
        ]"#;
        let mut messages = Vec::new();
        collect_blocks(&mut messages, Role::User, content);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, Role::User);
        assert_eq!(messages[0].text, "hello");
        assert_eq!(messages[1].role, Role::Tool);
        assert_eq!(messages[1].text, "shell");
    }
}
