//! Utilidades comuns aos leitores de cada app.

use std::path::PathBuf;

use anyhow::{Context, Result};

/// Pasta pessoal do usuário em qualquer sistema.
pub fn home() -> Result<PathBuf> {
    directories::BaseDirs::new()
        .map(|base| base.home_dir().to_path_buf())
        .context("diretório home não encontrado")
}

/// Junta os espaços em branco e corta em `max` caracteres, com reticências.
pub fn truncate(text: &str, max: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() <= max {
        clean
    } else {
        let mut out: String = clean.chars().take(max).collect();
        out.push('…');
        out
    }
}
