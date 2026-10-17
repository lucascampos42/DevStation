//! Exportação de conversas para arquivo.

use crate::modules::history::model::Session;

/// Grava a conversa em Markdown na pasta Downloads (ou na home, se não houver).
pub(crate) fn save_markdown(
    session: &Session,
    markdown: &str,
) -> anyhow::Result<std::path::PathBuf> {
    let dirs =
        directories::UserDirs::new().ok_or_else(|| anyhow::anyhow!("home não encontrada"))?;
    let dir = dirs
        .download_dir()
        .map(|d| d.to_path_buf())
        .unwrap_or_else(|| dirs.home_dir().to_path_buf());
    let slug: String = session
        .title_or_id()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .take(8)
        .collect::<Vec<_>>()
        .join("-");
    // O id vem dos arquivos dos outros apps: higieniza para não sair da pasta.
    let name = if slug.is_empty() {
        crate::modules::history::sources::safe_name(&session.id)
    } else {
        slug
    };
    // `create_new` falha se o arquivo já existir: nunca sobrescreve nada.
    for n in 1..1000 {
        let path = if n == 1 {
            dir.join(format!("chathist-{name}.md"))
        } else {
            dir.join(format!("chathist-{name}-{n}.md"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                std::io::Write::write_all(&mut file, markdown.as_bytes())?;
                return Ok(path);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err.into()),
        }
    }
    anyhow::bail!("arquivos demais com o mesmo nome em {}", dir.display())
}
