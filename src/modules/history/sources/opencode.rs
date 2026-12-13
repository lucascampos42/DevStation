use std::path::PathBuf;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};

use super::export_snapshot;
use crate::modules::history::model::{Message, Role, Session, Source, push_text, transcript};

fn db_path() -> Result<PathBuf> {
    // OpenCode segue XDG em todas as plataformas (inclusive macOS e Windows).
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(xdg).join("opencode").join("opencode.db"));
    }
    let home = super::util::home()?;
    Ok(home
        .join(".local")
        .join("share")
        .join("opencode")
        .join("opencode.db"))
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
        "SELECT id, COALESCE(title, ''), COALESCE(directory, ''),
                COALESCE(time_updated, time_created, 0),
                COALESCE((SELECT json_extract(m.data, '$.model.id')
                            FROM session_message m
                           WHERE m.session_id = session_v2.id AND m.type = 'assistant'
                           ORDER BY m.seq DESC
                           LIMIT 1), '')
           FROM session_v2
          ORDER BY time_updated DESC",
    )?;

    let rows = stmt.query_map([], |row| {
        Ok(Session {
            source: Source::OpenCode,
            id: row.get(0)?,
            title: row.get(1)?,
            project: row.get(2)?,
            updated: row.get(3)?,
            preview: String::new(),
            model: row.get(4)?,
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
        "SELECT m.type,
                COALESCE(json_extract(m.data, '$.text'), ''),
                p.type,
                COALESCE(json_extract(p.data, '$.text'), ''),
                COALESCE(json_extract(p.data, '$.name'), '')
           FROM session_message m
           LEFT JOIN session_part p ON p.message_id = m.id
          WHERE m.session_id = ?1
          ORDER BY m.seq, p.ordinal",
    )?;

    let mut rows = stmt.query([&session.id])?;
    let mut out = Vec::new();

    while let Some(row) = rows.next()? {
        let kind: String = row.get(0)?;
        let message_text: String = row.get(1)?;
        let part_type: Option<String> = row.get(2)?;
        let part_text: String = row.get(3)?;
        let tool_name: String = row.get(4)?;

        match part_type.as_deref() {
            Some("text") => push_text(&mut out, Role::Assistant, &part_text),
            Some("tool") => push_text(&mut out, Role::Tool, &tool_name),
            _ => {
                let role = match kind.as_str() {
                    "user" => Role::User,
                    "system" => Role::System,
                    "assistant" => Role::Assistant,
                    _ => continue,
                };
                push_text(&mut out, role, &message_text);
            }
        }
    }

    Ok(out)
}

pub fn trash(session: &Session) -> Result<PathBuf> {
    let messages = detail(session).unwrap_or_default();
    let path = db_path()?;
    let conn = Connection::open(&path)?;
    let mut tables = Vec::new();
    for (table, filter) in [
        ("session_v2", "id = ?1"),
        ("session_message", "session_id = ?1"),
        ("session_part", "session_id = ?1"),
    ] {
        let rows = super::dump_rows(&conn, table, filter, &session.id)?;
        tables.push(serde_json::json!({ "table": table, "rows": rows }));
    }
    super::dump_children(&conn, "session_v2", &session.id, &mut tables)?;
    let restore = serde_json::json!({ "db": path.to_string_lossy(), "rows": tables });
    let snapshot = export_snapshot(session, &transcript(&messages), &restore)?;

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM session_part WHERE session_id = ?1",
        [&session.id],
    )?;
    tx.execute(
        "DELETE FROM session_message WHERE session_id = ?1",
        [&session.id],
    )?;
    tx.execute("DELETE FROM session_v2 WHERE id = ?1", [&session.id])?;
    tx.commit()?;

    Ok(snapshot)
}
