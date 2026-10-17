use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::Value;

use super::util::truncate;
use super::{export_snapshot, safe_name};
use crate::modules::history::model::{Message, Role, Session, Source, push_text, transcript};

fn root() -> Result<PathBuf> {
    let home = super::util::home()?;
    Ok(home.join(".claude").join("projects"))
}

pub fn list() -> Result<Vec<Session>> {
    let root = root()?;
    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    for project in std::fs::read_dir(&root)? {
        let project = project?;
        if !project.file_type()?.is_dir() {
            continue;
        }
        let project_name = project_name(&project.path());
        for file in std::fs::read_dir(project.path())? {
            let file = file?;
            let path = file.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|e| e.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            let Ok(meta) = file.metadata() else { continue };
            let updated = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);

            let (preview, cwd, model) = scan_head(&path);
            out.push(Session {
                source: Source::Claude,
                title: if preview.is_empty() {
                    id.clone()
                } else {
                    preview.clone()
                },
                id,
                project: cwd.unwrap_or_else(|| project_name.clone()),
                updated,
                preview,
                model,
            });
        }
    }
    Ok(out)
}

pub fn detail(session: &Session) -> Result<Vec<Message>> {
    let path = find_file(session)?;
    let file = std::fs::File::open(&path).with_context(|| format!("abrir {}", path.display()))?;
    let reader = BufReader::new(file);

    let mut out = Vec::new();
    for line in reader.lines() {
        let Ok(line) = line else { continue };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let kind = value.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let Some(content) = value.get("message").and_then(|m| m.get("content")) else {
            continue;
        };
        match kind {
            "user" => collect_blocks(&mut out, Role::User, content),
            "assistant" => collect_blocks(&mut out, Role::Assistant, content),
            _ => {}
        }
    }
    Ok(out)
}

fn collect_blocks(out: &mut Vec<Message>, role: Role, content: &Value) {
    if let Some(text) = content.as_str() {
        push_text(out, role, text);
        return;
    }
    let Some(blocks) = content.as_array() else {
        return;
    };
    for block in blocks {
        match block.get("type").and_then(|t| t.as_str()) {
            Some("text") => push_text(
                out,
                role,
                block.get("text").and_then(|t| t.as_str()).unwrap_or(""),
            ),
            Some("tool_use") => push_text(
                out,
                Role::Tool,
                block.get("name").and_then(|n| n.as_str()).unwrap_or("tool"),
            ),
            _ => {}
        }
    }
}

pub fn trash(session: &Session) -> Result<PathBuf> {
    let source = find_file(session)?;
    let messages = detail(session).unwrap_or_default();
    let kept = format!("{}.jsonl", safe_name(&session.id));
    let restore = serde_json::json!({
        "file": { "original": source.to_string_lossy(), "kept": kept },
    });
    let snapshot = export_snapshot(session, &transcript(&messages), &restore)?;

    let dir = super::trash_root()?.join(Source::Claude.key());
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(&kept);

    super::move_file(&source, &target)?;

    Ok(snapshot)
}

fn find_file(session: &Session) -> Result<PathBuf> {
    let root = root()?;
    for project in std::fs::read_dir(&root)? {
        let project = project?;
        if !project.file_type()?.is_dir() {
            continue;
        }
        let candidate = project.path().join(format!("{}.jsonl", session.id));
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    anyhow::bail!("arquivo da sessão não encontrado")
}

fn project_name(dir: &Path) -> String {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim_start_matches('-');
    format!("/{}", name.replace('-', "/"))
}

/// Lê o início do arquivo e devolve (primeiro texto do usuário, cwd real).
/// O nome da pasta é uma codificação com perdas do caminho (`/`, `\\`, `.`,
/// `:` viram `-`), então o `cwd` gravado nas linhas é preferido.
fn scan_head(path: &Path) -> (String, Option<String>, String) {
    let Ok(file) = std::fs::File::open(path) else {
        return (String::new(), None, String::new());
    };
    let mut preview = None;
    let mut cwd = None;
    let mut model = String::new();
    for line in BufReader::new(file).lines().take(400) {
        let Ok(line) = line else { continue };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if cwd.is_none() {
            cwd = value
                .get("cwd")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(str::to_string);
        }
        if preview.is_none() {
            preview = user_text(&value);
        }
        if model.is_empty()
            && let Some(found) = value
                .get("message")
                .and_then(|m| m.get("model"))
                .and_then(Value::as_str)
                .filter(|m| !m.starts_with('<'))
        {
            model = found.to_string();
        }
        if preview.is_some() && cwd.is_some() && !model.is_empty() {
            break;
        }
    }
    (preview.unwrap_or_default(), cwd, model)
}

fn user_text(value: &Value) -> Option<String> {
    {
        if value.get("type").and_then(|t| t.as_str()) != Some("user") {
            return None;
        }
        let content = value.get("message")?.get("content")?;
        let text = content
            .as_str()
            .map(str::to_string)
            .or_else(|| {
                content.as_array()?.iter().find_map(|block| {
                    (block.get("type")?.as_str()? == "text")
                        .then(|| block.get("text")?.as_str().map(str::to_string))
                        .flatten()
                })
            })
            .unwrap_or_default();
        let text = text.trim();
        if text.is_empty() || text.starts_with('<') {
            return None;
        }
        Some(truncate(text, 120))
    }
}
