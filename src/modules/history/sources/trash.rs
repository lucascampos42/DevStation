//! Lixeira: snapshot JSON de cada conversa excluída, listagem, apagar de vez
//! e restauração no app de origem.

use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::modules::history::model::{Session, Source};

pub fn trash_root() -> Result<PathBuf> {
    let base = directories::BaseDirs::new().context("diretório home não encontrado")?;
    Ok(base.data_dir().join("chathist").join("trash"))
}

/// A conversation moved to the trash: the JSON snapshot plus, for some apps,
/// the raw file kept beside it.
#[derive(Clone)]
pub struct TrashEntry {
    pub path: PathBuf,
    pub source: Source,
    pub id: String,
    pub title: String,
    pub project: String,
    pub trashed_at: String,
}

/// Só os campos da listagem: a transcrição não é desserializada aqui, para a
/// lixeira não manter na RAM o texto de todas as conversas.
#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct SnapshotMeta {
    id: String,
    title: String,
    project: String,
    trashed_at: String,
}

fn snapshot_meta(raw: &str) -> Option<SnapshotMeta> {
    serde_json::from_str(raw).ok()
}

impl TrashEntry {
    pub fn project_name(&self) -> String {
        Session::project_label(&self.project)
    }

    pub fn title_or_id(&self) -> &str {
        if !self.title.is_empty() {
            &self.title
        } else if !self.id.is_empty() {
            &self.id
        } else {
            "(sem título)"
        }
    }

    pub fn trashed_short(&self) -> String {
        self.trashed_at
            .parse::<jiff::Timestamp>()
            .map(|when| {
                when.to_zoned_datetime(jiff::tz::TimeZone::system())
                    .strftime("%d/%m %H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    }
}

pub fn trash_entries() -> Vec<TrashEntry> {
    let Ok(root) = trash_root() else {
        return Vec::new();
    };
    let mut out = Vec::new();

    for source in Source::ALL {
        let Ok(dir) = std::fs::read_dir(root.join(source.key())) else {
            continue;
        };
        for file in dir.flatten() {
            let path = file.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(meta) = snapshot_meta(&raw) else {
                continue;
            };
            out.push(TrashEntry {
                source,
                id: meta.id,
                title: meta.title,
                project: meta.project,
                trashed_at: meta.trashed_at,
                path,
            });
        }
    }

    out.sort_by(|a, b| b.trashed_at.cmp(&a.trashed_at));
    out
}

/// Texto salvo no snapshot; lido só quando a entrada é aberta.
pub fn trash_transcript(path: &std::path::Path) -> Result<String> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("ler {}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&raw)?;
    Ok(value
        .get("transcript")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string())
}

/// Removes the snapshot and any raw file kept next to it. Irreversible.
pub fn purge(entry: &TrashEntry) -> Result<()> {
    for ext in ["json", "jsonl", "db"] {
        let path = entry.path.with_extension(ext);
        if path.exists() {
            std::fs::remove_file(&path).with_context(|| format!("apagar {}", path.display()))?;
        }
    }
    Ok(())
}

/// Caminho do snapshot ainda não efetivado de uma conversa.
pub fn pending_snapshot(session: &Session) -> Result<PathBuf> {
    Ok(trash_root()?
        .join(session.source.key())
        .join(format!("{}.json.tmp", trash_stem(session)?)))
}

/// Nome da conversa na lixeira. O Goose reaproveita ids: a segunda conversa com o
/// mesmo id ganha um número em vez de apagar a primeira.
pub fn trash_stem(session: &Session) -> Result<String> {
    let dir = trash_root()?.join(session.source.key());
    Ok(free_stem(&dir, &safe_name(&session.id)))
}

fn free_stem(dir: &std::path::Path, name: &str) -> String {
    std::iter::once(name.to_string())
        .chain((2..).map(|n| format!("{name}-{n}")))
        .find(|stem| !dir.join(format!("{stem}.json")).exists())
        .unwrap_or_default()
}

/// Move um arquivo, com cópia + remoção quando `rename` não serve (outro disco).
/// Se a remoção da origem falhar, apaga a cópia: o arquivo nunca fica duplicado.
pub fn move_file(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(err) = std::fs::copy(from, to) {
        // Cópia pela metade não pode passar por arquivo bom.
        let _ = std::fs::remove_file(to);
        return Err(err).with_context(|| format!("copiar {}", from.display()));
    }
    if let Err(err) = std::fs::remove_file(from) {
        let _ = std::fs::remove_file(to);
        return Err(err).with_context(|| format!("remover {}", from.display()));
    }
    Ok(())
}

/// Writes a self-contained JSON snapshot (metadata + full transcript) so a
/// deletion is recoverable by hand even when the original store is gone.
pub fn export_snapshot(
    session: &Session,
    transcript: &str,
    restore: &serde_json::Value,
) -> Result<PathBuf> {
    let dir = trash_root()?.join(session.source.key());
    std::fs::create_dir_all(&dir).with_context(|| format!("criar {}", dir.display()))?;

    // Fica como `.json.tmp` (fora da listagem) até a remoção no app dar certo;
    // `sources::trash` efetiva ou apaga.
    let path = pending_snapshot(session)?;
    let payload = serde_json::json!({
        "app": "chathist",
        "format": 1,
        "source": session.source.key(),
        "id": session.id,
        "title": session.title,
        "project": session.project,
        "updated": session.updated,
        "trashed_at": jiff::Timestamp::now().to_string(),
        "transcript": transcript,
        "restore": restore,
    });
    std::fs::write(&path, serde_json::to_vec_pretty(&payload)?)
        .with_context(|| format!("escrever {}", path.display()))?;
    Ok(path)
}

pub fn safe_name(id: &str) -> String {
    let name: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() {
        "session".to_string()
    } else {
        name
    }
}

/// Lê as linhas de `table` que casam com `filter` (um `WHERE` com `?1`) como
/// objetos JSON coluna → valor, para a restauração poder reinseri-las.
pub fn dump_rows(
    conn: &rusqlite::Connection,
    table: &str,
    filter: &str,
    id: &str,
) -> Result<Vec<serde_json::Value>> {
    use rusqlite::types::ValueRef;
    let mut stmt = conn.prepare(&format!("SELECT * FROM {table} WHERE {filter}"))?;
    let columns: Vec<String> = stmt.column_names().map(|c| c.to_string()).collect();
    let mut rows = stmt.query([id])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut object = serde_json::Map::new();
        for (i, name) in columns.iter().enumerate() {
            let value = match row.get_ref(i)? {
                ValueRef::Null => serde_json::Value::Null,
                ValueRef::Integer(n) => n.into(),
                ValueRef::Real(f) => f.into(),
                ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned().into(),
                ValueRef::Blob(b) => serde_json::json!({ "$blob": to_hex(b) }),
            };
            object.insert(name.clone(), value);
        }
        out.push(serde_json::Value::Object(object));
    }
    Ok(out)
}

/// Guarda também as linhas das outras tabelas ligadas a `parent`: apagar a
/// conversa apaga todas em cascata, e elas mudam de versão para versão do app.
pub fn dump_children(
    conn: &rusqlite::Connection,
    parent: &str,
    id: &str,
    tables: &mut Vec<serde_json::Value>,
) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT m.name, f.\"from\"
           FROM sqlite_master m, pragma_foreign_key_list(m.name) f
          WHERE m.type = 'table' AND f.\"table\" = ?1",
    )?;
    let children: Vec<(String, String)> = stmt
        .query_map([parent], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (table, column) in children {
        if tables.iter().any(|saved| saved["table"] == table.as_str()) {
            continue;
        }
        let filter = format!("{} = ?1", quote_ident(&column));
        let rows = dump_rows(conn, &quote_ident(&table), &filter, id)?;
        tables.push(serde_json::json!({ "table": table, "rows": rows, "optional": true }));
    }
    Ok(())
}

fn insert_rows(tx: &rusqlite::Transaction, table: &str, rows: &[serde_json::Value]) -> Result<()> {
    use rusqlite::types::Value as Sql;
    for row in rows {
        let Some(object) = row.as_object() else {
            continue;
        };
        let names: Vec<String> = object.keys().map(|k| quote_ident(k)).collect();
        let marks: Vec<String> = (1..=object.len()).map(|i| format!("?{i}")).collect();
        let values: Vec<Sql> = object
            .values()
            .map(|v| match v {
                serde_json::Value::Null => Sql::Null,
                serde_json::Value::Bool(b) => Sql::Integer(*b as i64),
                serde_json::Value::Number(n) => n
                    .as_i64()
                    .map(Sql::Integer)
                    .unwrap_or_else(|| Sql::Real(n.as_f64().unwrap_or(0.0))),
                serde_json::Value::String(s) => Sql::Text(s.clone()),
                other => other
                    .get("$blob")
                    .and_then(|h| h.as_str())
                    .and_then(from_hex)
                    .map(Sql::Blob)
                    .unwrap_or_else(|| Sql::Text(other.to_string())),
            })
            .collect();
        tx.execute(
            &format!(
                "INSERT INTO {} ({}) VALUES ({})",
                quote_ident(table),
                names.join(", "),
                marks.join(", ")
            ),
            rusqlite::params_from_iter(values),
        )
        .with_context(|| format!("reinserir em {table}"))?;
    }
    Ok(())
}

/// Nome de tabela/coluna entre aspas, com aspas internas dobradas: o snapshot
/// é um JSON em disco e não pode virar SQL arbitrário se for adulterado.
fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Devolve uma conversa da lixeira ao app de origem: reinsere as linhas no
/// banco e/ou move o arquivo guardado de volta ao caminho original. Só remove o
/// snapshot depois que tudo deu certo.
pub fn restore(entry: &TrashEntry) -> Result<()> {
    let raw = std::fs::read_to_string(&entry.path)
        .with_context(|| format!("ler {}", entry.path.display()))?;
    let snapshot: serde_json::Value = serde_json::from_str(&raw)?;
    let info = snapshot
        .get("restore")
        .filter(|v| v.is_object())
        .context("esta conversa foi para a lixeira antes de existir a restauração; abra o JSON para recuperar à mão")?;

    let file = info.get("file").and_then(|f| {
        let original = PathBuf::from(f.get("original")?.as_str()?);
        let kept = f.get("kept")?.as_str()?;
        Some((kept.to_string(), original))
    });
    let file = match file {
        Some((kept, original)) => {
            // Só um nome simples ao lado do snapshot, nunca `../` ou caminho absoluto.
            anyhow::ensure!(
                !kept.is_empty() && kept == safe_name(&kept) && kept != "." && kept != "..",
                "nome de arquivo inválido no snapshot: {kept}"
            );
            anyhow::ensure!(
                original.is_absolute(),
                "caminho original inválido: {}",
                original.display()
            );
            Some((entry.path.with_file_name(kept), original))
        }
        None => None,
    };
    if let Some((kept, original)) = &file {
        anyhow::ensure!(
            kept.exists(),
            "arquivo guardado não encontrado: {}",
            kept.display()
        );
        anyhow::ensure!(
            !original.exists(),
            "já existe um arquivo em {}",
            original.display()
        );
    }

    // Banco primeiro, dentro de uma transação: se mover o arquivo falhar, nada
    // é gravado.
    let mut db = None;
    if let (Some(path), Some(tables)) = (
        info.get("db").and_then(|d| d.as_str()),
        info.get("rows").and_then(|r| r.as_array()),
    ) {
        // Sem criar: um banco vazio no lugar do que sumiu atrapalharia o app de origem.
        let conn = rusqlite::Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .with_context(|| format!("abrir {path}"))?;
        db = Some((conn, tables.clone()));
    }
    let tx = match &db {
        Some((conn, tables)) => {
            let tx = conn.unchecked_transaction()?;
            for table in tables {
                let name = table
                    .get("table")
                    .and_then(|t| t.as_str())
                    .unwrap_or_default();
                let rows = table
                    .get("rows")
                    .and_then(|r| r.as_array())
                    .cloned()
                    .unwrap_or_default();
                if table["optional"] == true {
                    // Extras que podem depender do que o app já limpou: a conversa
                    // volta mesmo sem eles.
                    for row in &rows {
                        let _ = insert_rows(&tx, name, std::slice::from_ref(row));
                    }
                } else {
                    insert_rows(&tx, name, &rows)?;
                }
            }
            Some(tx)
        }
        None => None,
    };

    if let Some((kept, original)) = &file {
        if let Some(parent) = original.parent() {
            std::fs::create_dir_all(parent)?;
        }
        move_file(kept, original)?;
    }
    if let Some(tx) = tx
        && let Err(err) = tx.commit()
    {
        // Desfaz a volta do arquivo para não deixar a conversa pela metade.
        if let Some((kept, original)) = &file {
            let _ = move_file(original, kept);
        }
        return Err(err.into());
    }

    std::fs::remove_file(&entry.path)?;
    Ok(())
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    #[test]
    fn rows_round_trip_through_json() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE t (id TEXT PRIMARY KEY, n INTEGER, f REAL, b BLOB, z TEXT);
             INSERT INTO t VALUES ('a', 7, 1.5, x'00ff10', NULL);",
        )
        .unwrap();
        let rows = dump_rows(&conn, "t", "id = ?1", "a").unwrap();
        conn.execute("DELETE FROM t", []).unwrap();

        let tx = conn.unchecked_transaction().unwrap();
        insert_rows(&tx, "t", &rows).unwrap();
        tx.commit().unwrap();

        let (n, f, b): (i64, f64, Vec<u8>) = conn
            .query_row("SELECT n, f, b FROM t WHERE id = 'a'", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!((n, f, b), (7, 1.5, vec![0x00, 0xff, 0x10]));
    }

    #[test]
    fn rows_deleted_in_cascade_come_back() {
        let dir = std::env::temp_dir().join(format!("chathist-cascade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.db");
        let _ = std::fs::remove_file(&path);
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE s (id TEXT PRIMARY KEY);
             CREATE TABLE blob (hash TEXT PRIMARY KEY);
             CREATE TABLE inbox (sid TEXT REFERENCES s(id) ON DELETE CASCADE, n INTEGER);
             CREATE TABLE ref (sid TEXT REFERENCES s(id) ON DELETE CASCADE,
                               hash TEXT REFERENCES blob(hash));
             INSERT INTO s VALUES ('a'), ('b');
             INSERT INTO blob VALUES ('h');
             INSERT INTO inbox VALUES ('a', 1), ('b', 2);
             INSERT INTO ref VALUES ('a', 'h');",
        )
        .unwrap();
        let rows = dump_rows(&conn, "s", "id = ?1", "a").unwrap();
        let mut tables = vec![serde_json::json!({ "table": "s", "rows": rows })];
        dump_children(&conn, "s", "a", &mut tables).unwrap();
        assert_eq!(tables.len(), 3);
        // O blob some enquanto a conversa está na lixeira: só a referência se perde.
        conn.execute_batch("DELETE FROM s WHERE id = 'a'; DELETE FROM blob;")
            .unwrap();

        let snapshot = dir.join("a.json");
        let info = serde_json::json!({ "restore": { "db": path, "rows": tables } });
        std::fs::write(&snapshot, info.to_string()).unwrap();
        let entry = TrashEntry {
            path: snapshot,
            source: Source::OpenCode,
            id: "a".into(),
            title: String::new(),
            project: String::new(),
            trashed_at: String::new(),
        };
        restore(&entry).unwrap();
        let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(count("SELECT count(*) FROM s"), 2);
        assert_eq!(count("SELECT n FROM inbox WHERE sid = 'a'"), 1);
        assert_eq!(count("SELECT count(*) FROM ref"), 0);
        // O Windows não apaga arquivo aberto.
        drop(conn);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// O chathist avulso e as versões antigas gravam o fuso como `+00:00`, não `Z`.
    #[test]
    fn reads_trash_dates_in_both_formats() {
        let parse = |text: &str| text.parse::<jiff::Timestamp>().unwrap();
        assert_eq!(
            parse("2026-12-13T10:00:00.123456789+00:00"),
            parse("2026-12-13T10:00:00.123456789Z")
        );
    }

    #[test]
    fn repeated_ids_do_not_overwrite_the_trash() {
        let dir = std::env::temp_dir().join(format!("chathist-stem-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_stem(&dir, "x"), "x");
        std::fs::write(dir.join("x.json"), "{}").unwrap();
        assert_eq!(free_stem(&dir, "x"), "x-2");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restores_kept_file_and_drops_snapshot() {
        let dir = std::env::temp_dir().join(format!("chathist-restore-{}", std::process::id()));
        let trash = dir.join("trash");
        std::fs::create_dir_all(&trash).unwrap();
        let original = dir.join("proj").join("abc.jsonl");
        std::fs::write(trash.join("abc.jsonl"), "{}\n").unwrap();
        let snapshot = trash.join("abc.json");
        std::fs::write(
            &snapshot,
            serde_json::json!({
                "restore": { "file": { "original": original, "kept": "abc.jsonl" } }
            })
            .to_string(),
        )
        .unwrap();

        let entry = TrashEntry {
            path: snapshot.clone(),
            source: Source::Claude,
            id: "abc".into(),
            title: String::new(),
            project: String::new(),
            trashed_at: String::new(),
        };
        restore(&entry).unwrap();
        assert!(original.exists());
        assert!(!snapshot.exists());
        assert!(!trash.join("abc.jsonl").exists());

        // Snapshot antigo, sem bloco de restauração: erro claro, nada some.
        std::fs::write(&snapshot, "{}").unwrap();
        assert!(restore(&entry).is_err());
        assert!(snapshot.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_tampered_snapshot() {
        let dir = std::env::temp_dir().join(format!("chathist-tamper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let snapshot = dir.join("x.json");
        let entry = TrashEntry {
            path: snapshot.clone(),
            source: Source::Claude,
            id: "x".into(),
            title: String::new(),
            project: String::new(),
            trashed_at: String::new(),
        };
        for kept in ["../x.jsonl", "/etc/passwd", "a/b.jsonl", ".."] {
            std::fs::write(
                &snapshot,
                serde_json::json!({
                    "restore": { "file": { "original": dir.join("o"), "kept": kept } }
                })
                .to_string(),
            )
            .unwrap();
            assert!(restore(&entry).is_err(), "aceitou {kept}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_metadata_without_loading_transcript_first() {
        let dir = std::env::temp_dir().join(format!("chathist-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.json");
        std::fs::write(
            &path,
            serde_json::json!({
                "id": "abc", "title": "Título", "project": "/p", "trashed_at": "2026",
                "transcript": "## USER\nsegredo",
            })
            .to_string(),
        )
        .unwrap();
        let meta = snapshot_meta(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((meta.id.as_str(), meta.title.as_str()), ("abc", "Título"));
        assert_eq!(trash_transcript(&path).unwrap(), "## USER\nsegredo");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quotes_identifiers() {
        assert_eq!(quote_ident("part"), "\"part\"");
        assert_eq!(quote_ident("a\"; DROP"), "\"a\"\"; DROP\"");
    }
}
