use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags};

use super::export_snapshot;
use super::util::truncate;
use crate::modules::history::model::{Message, Role, Session, Source, transcript};

/// Both Antigravity apps share the same on-disk layout.
fn stores() -> Vec<(Source, PathBuf)> {
    let Some(base) = directories::BaseDirs::new() else {
        return Vec::new();
    };
    let gemini = base.home_dir().join(".gemini");
    [
        (Source::Antigravity, gemini.join("antigravity")),
        (Source::AntigravityIde, gemini.join("antigravity-ide")),
    ]
    .into_iter()
    .filter(|(_, dir)| has_index(dir))
    .collect()
}

/// The IDE creates an empty placeholder before its index is usable.
fn has_index(dir: &std::path::Path) -> bool {
    std::fs::metadata(dir.join("conversation_summaries.db"))
        .map(|meta| meta.len() > 0)
        .unwrap_or(false)
}

fn store_for(source: Source) -> Result<PathBuf> {
    stores()
        .into_iter()
        .find(|(s, _)| *s == source)
        .map(|(_, dir)| dir)
        .context("diretório do Antigravity não encontrado")
}

fn open_index(store: &Path) -> Result<Connection> {
    let path = store.join("conversation_summaries.db");
    Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("abrir {}", path.display()))
}

pub fn list() -> Result<Vec<Session>> {
    let mut out = Vec::new();

    // One broken store (locked while the app is starting, for example) must not
    // hide the sessions from the others.
    for (source, store) in stores() {
        if let Ok(mut found) = list_store(source, &store) {
            out.append(&mut found);
        }
    }

    Ok(out)
}

fn list_store(source: Source, store: &Path) -> Result<Vec<Session>> {
    let conn = open_index(store)?;
    let mut stmt = conn.prepare(
        "SELECT conversation_id,
                COALESCE(title, ''),
                COALESCE(preview, ''),
                COALESCE(workspace_uris, ''),
                COALESCE(last_modified_time, '')
           FROM conversation_summaries
          ORDER BY last_modified_time DESC",
    )?;

    let rows = stmt.query_map([], |row| {
        let id: String = row.get(0)?;
        let title: String = row.get(1)?;
        let preview: String = row.get(2)?;
        let workspace: String = row.get(3)?;
        let updated: String = row.get(4)?;

        let preview = preview.trim().to_string();
        let title = if title.trim().is_empty() {
            if preview.is_empty() {
                format!("conversa {}", id.chars().take(8).collect::<String>())
            } else {
                truncate(&preview, 120)
            }
        } else {
            title
        };

        Ok(Session {
            source,
            title,
            id,
            project: project_from_uris(&workspace),
            updated: parse_timestamp(&updated),
            preview,
            model: String::new(),
        })
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn detail(session: &Session) -> Result<Vec<Message>> {
    let store = store_for(session.source)?;
    let mut out = fts_messages(&store, &session.id)?;

    if out.is_empty() {
        out = raw_messages(&store, &session.id).unwrap_or_default();
    }
    if out.is_empty() && !session.preview.is_empty() {
        out.push(Message {
            role: Role::Other,
            text: session.preview.clone(),
        });
    }
    Ok(out)
}

fn fts_messages(store: &Path, id: &str) -> Result<Vec<Message>> {
    let conn = open_index(store)?;
    let mut stmt = conn.prepare(
        "SELECT COALESCE(user_body, ''), COALESCE(agent_body, '')
           FROM conversations_fts
          WHERE conversation_id = ?1 AND chunk_index >= 0
          ORDER BY chunk_index",
    )?;

    let mut rows = stmt.query([id])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let user: String = row.get(0)?;
        let agent: String = row.get(1)?;
        push_body(&mut out, Role::User, &user);
        push_body(&mut out, Role::Assistant, &agent);
    }
    Ok(out)
}

fn push_body(out: &mut Vec<Message>, role: Role, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    crate::modules::history::model::push_text(out, role, text);
}

/// The app stores each step as a protobuf blob, so we scrape printable UTF-8
/// runs in order. Enough to read the conversation; not a full protobuf decode.
fn raw_messages(store: &Path, id: &str) -> Result<Vec<Message>> {
    let path = store.join("conversations").join(format!("{id}.db"));
    if !path.exists() {
        return Ok(Vec::new());
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("abrir {}", path.display()))?;
    let mut stmt = conn.prepare("SELECT step_payload FROM steps ORDER BY idx")?;

    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    while let Some(row) = rows.next()? {
        let payload: Vec<u8> = row.get(0)?;
        for run in printable_runs(&payload) {
            if seen.insert(run.clone()) {
                out.push(Message {
                    role: Role::Other,
                    text: run,
                });
            }
        }
    }
    Ok(out)
}

fn printable_runs(bytes: &[u8]) -> Vec<String> {
    const MIN: usize = 24;
    let mut runs = Vec::new();

    for chunk in bytes.utf8_chunks() {
        let parts = chunk
            .valid()
            .split(|c: char| c.is_control() && c != '\n' && c != '\t');
        for text in parts.map(str::trim) {
            // Require prose: filters ids, hex/base64 blobs and tool names.
            if text.len() >= MIN && text.contains(' ') {
                runs.push(text.to_string());
            }
        }
    }
    runs
}

pub fn trash(session: &Session) -> Result<PathBuf> {
    let store = store_for(session.source)?;
    let messages = detail(session).unwrap_or_default();
    let index_path = store.join("conversation_summaries.db");
    let mut tables = Vec::new();
    {
        let conn = Connection::open_with_flags(&index_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        for (table, filter) in [
            ("conversation_summaries", "conversation_id = ?1"),
            (
                "conversation_parents",
                "conversation_id = ?1 OR parent_id = ?1",
            ),
            ("conversations_fts", "conversation_id = ?1"),
        ] {
            let rows = super::dump_rows(&conn, table, filter, &session.id)?;
            tables.push(serde_json::json!({ "table": table, "rows": rows }));
        }
    }
    let kept = format!("{}.db", super::trash_stem(session)?);
    let raw_path = store
        .join("conversations")
        .join(format!("{}.db", session.id));
    let mut restore = serde_json::json!({
        "db": index_path.to_string_lossy(),
        "rows": tables,
    });
    if raw_path.exists() {
        restore["file"] = serde_json::json!({
            "original": raw_path.to_string_lossy(),
            "kept": kept,
        });
    }
    let snapshot = export_snapshot(session, &transcript(&messages), &restore)?;

    // Remove it from the index so the app stops listing the conversation.
    let path = index_path;
    let conn = Connection::open(&path)
        .with_context(|| format!("abrir {} para escrita", path.display()))?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM conversations_fts WHERE conversation_id = ?1",
        [&session.id],
    )?;
    tx.execute(
        "DELETE FROM conversation_parents WHERE conversation_id = ?1 OR parent_id = ?1",
        [&session.id],
    )?;
    tx.execute(
        "DELETE FROM conversation_summaries WHERE conversation_id = ?1",
        [&session.id],
    )?;

    // Banco bruto vai para o lado do snapshot ainda com a transação aberta: se
    // mover falhar, o índice não muda; se o commit falhar, o arquivo volta.
    let mut moved = None;
    if raw_path.exists() {
        let dir = super::trash_root()?.join(session.source.key());
        std::fs::create_dir_all(&dir)?;
        let target = dir.join(&kept);
        super::move_file(&raw_path, &target)?;
        moved = Some(target);
    }
    if let Err(err) = tx.commit() {
        if let Some(target) = moved {
            let _ = super::move_file(&target, &raw_path);
        }
        return Err(err.into());
    }

    Ok(snapshot)
}

fn parse_timestamp(value: &str) -> i64 {
    if value.trim().is_empty() {
        return 0;
    }
    for format in ["%Y-%m-%d %H:%M:%S%.f%:z", "%Y-%m-%d %H:%M:%S%.f"] {
        // Com fuso primeiro: o `NaiveDateTime` aceita o texto e ignora o fuso.
        if let Ok(dt) = chrono::DateTime::parse_from_str(value, format) {
            return dt.timestamp_millis().max(0);
        }
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(value, format) {
            return dt.and_utc().timestamp_millis().max(0);
        }
    }
    0
}

fn project_from_uris(raw: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return String::new();
    };
    let Some(first) = value
        .as_array()
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
    else {
        return String::new();
    };
    file_uri_to_path(first)
}

/// `file:///home/a%20b` → `/home/a b`; `file:///c%3A/Users/x` → `c:/Users/x`.
fn file_uri_to_path(uri: &str) -> String {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(hex) = raw.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    let mut path = String::from_utf8_lossy(&out).into_owned();
    // "/c:/..." → "c:/..."
    let b = path.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        path.remove(0);
    }
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        path
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod uri_tests {
    use super::file_uri_to_path;

    #[test]
    fn decodes_unix_and_windows() {
        assert_eq!(file_uri_to_path("file:///home/a%20b/"), "/home/a b");
        assert_eq!(file_uri_to_path("file:///c%3A/Users/x"), "c:/Users/x");
        assert_eq!(file_uri_to_path("file:///"), "/");
        // "%" solto antes de letra acentuada não pode cortar a letra ao meio.
        assert_eq!(file_uri_to_path("file:///100%aé/x"), "/100%aé/x");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrapes_prose_but_not_ids() {
        // Wire-like bytes: a field tag, a UUID (no spaces) and a prose run.
        let mut blob = vec![0x0a, 0x24];
        blob.extend_from_slice(b"7740c329-646c-4357-b945-9fc1a05e4333");
        blob.push(0x12);
        blob.extend_from_slice("como faço a configuração do projeto?".as_bytes());
        blob.push(0x00);

        let runs = printable_runs(&blob);
        assert_eq!(
            runs,
            vec!["como faço a configuração do projeto?".to_string()]
        );
    }

    #[test]
    fn timestamps_respect_the_offset() {
        let utc = parse_timestamp("2026-12-01 12:00:00+00:00");
        assert_eq!(parse_timestamp("2026-12-01 09:00:00.0-03:00"), utc);
        assert_eq!(parse_timestamp("2026-12-01 12:00:00"), utc);
        // O Antigravity grava o ano 1 quando não sabe a data.
        assert_eq!(parse_timestamp("0001-01-01 00:00:00+00:00"), 0);
    }
}
