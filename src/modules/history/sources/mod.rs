pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod goose;
pub mod opencode;
mod trash;
mod util;

pub use trash::*;

use std::path::PathBuf;

use anyhow::Result;

use crate::modules::history::model::{Message, Session};

pub struct Listing {
    pub sessions: Vec<Session>,
    pub warnings: Vec<String>,
}

pub fn list_all() -> Listing {
    let mut sessions = Vec::new();
    let mut warnings = Vec::new();

    for (name, result) in [
        ("OpenCode", opencode::list()),
        ("Claude Code", claude::list()),
        ("Codex", codex::list()),
        ("Goose", goose::list()),
        ("Antigravity", antigravity::list()),
    ] {
        match result {
            Ok(mut found) => sessions.append(&mut found),
            Err(err) => warnings.push(format!("{name}: {err:#}")),
        }
    }

    sessions.sort_by_key(|s| std::cmp::Reverse(s.updated));
    Listing { sessions, warnings }
}

pub fn detail(session: &Session) -> Result<Vec<Message>> {
    match session.source {
        crate::modules::history::model::Source::OpenCode => opencode::detail(session),
        crate::modules::history::model::Source::Claude => claude::detail(session),
        crate::modules::history::model::Source::Codex => codex::detail(session),
        crate::modules::history::model::Source::Goose => goose::detail(session),
        crate::modules::history::model::Source::Antigravity
        | crate::modules::history::model::Source::AntigravityIde => antigravity::detail(session),
    }
}

/// Move a conversa para a lixeira. O snapshot só passa a valer (e aparece na
/// lixeira) depois que a remoção no app de origem deu certo; em falha, some.
pub fn trash(session: &Session) -> Result<PathBuf> {
    let result = trash_source(session);
    let pending = pending_snapshot(session)?;
    match result {
        Ok(tmp) => {
            let done = tmp.with_extension("");
            std::fs::rename(&tmp, &done)?;
            Ok(done)
        }
        Err(err) => {
            let _ = std::fs::remove_file(&pending);
            Err(err)
        }
    }
}

fn trash_source(session: &Session) -> Result<PathBuf> {
    match session.source {
        crate::modules::history::model::Source::OpenCode => opencode::trash(session),
        crate::modules::history::model::Source::Claude => claude::trash(session),
        crate::modules::history::model::Source::Codex => codex::trash(session),
        crate::modules::history::model::Source::Goose => goose::trash(session),
        crate::modules::history::model::Source::Antigravity
        | crate::modules::history::model::Source::AntigravityIde => antigravity::trash(session),
    }
}
