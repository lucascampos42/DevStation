//! Pastas geradas que dá para apagar e recriar: `target/`, `node_modules/`,
//! virtualenvs e `.next/`. Só entram quando o projeto prova que elas são
//! geradas (Cargo.toml, package.json, pyvenv.cfg), nunca `build/` ou `dist/`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub(crate) repo: String,
    pub(crate) path: PathBuf,
    pub(crate) kind: &'static str,
    pub(crate) size: u64,
}

/// Nomes que este módulo aceita apagar; qualquer outro caminho é recusado.
const ALLOWED: [&str; 5] = ["target", "node_modules", ".venv", "venv", ".next"];

pub(crate) fn find(repos: &[PathBuf]) -> Vec<Candidate> {
    let mut out = Vec::new();
    for repo in repos {
        let name = repo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let node = repo.join("package.json").is_file();
        let checks: [(&str, &'static str, bool); 5] = [
            ("target", "Rust", repo.join("Cargo.toml").is_file()),
            ("node_modules", "Node", node),
            (".next", "Next.js", node),
            (".venv", "Python", repo.join(".venv/pyvenv.cfg").is_file()),
            ("venv", "Python", repo.join("venv/pyvenv.cfg").is_file()),
        ];
        for (dir, kind, ok) in checks {
            let path = repo.join(dir);
            if ok && path.is_dir() {
                let size = dir_size(&path);
                out.push(Candidate {
                    repo: name.clone(),
                    path,
                    kind,
                    size,
                });
            }
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.size));
    out
}

/// Soma os arquivos sem seguir links simbólicos (não sai da pasta).
fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.path().symlink_metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total += meta.len();
            }
        }
    }
    total
}

/// Apaga só pastas com nome permitido, diretamente dentro de um repo conhecido.
pub(crate) fn remove(path: &Path, repos: &[PathBuf]) -> Result<(), String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let parent_ok = path.parent().is_some_and(|p| repos.iter().any(|r| r == p));
    let is_link = path
        .symlink_metadata()
        .map(|m| m.is_symlink())
        .unwrap_or(true);
    if !ALLOWED.contains(&name) || !parent_ok || is_link {
        return Err(format!("recusado: {}", path.display()));
    }
    std::fs::remove_dir_all(path).map_err(|err| format!("{}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_removes_only_generated_dirs() {
        let root = std::env::temp_dir().join(format!("devstation-clean-{}", std::process::id()));
        let repo = root.join("proj");
        std::fs::create_dir_all(repo.join("target/debug")).unwrap();
        std::fs::create_dir_all(repo.join("dist")).unwrap();
        std::fs::write(repo.join("Cargo.toml"), "").unwrap();
        std::fs::write(repo.join("target/debug/bin"), [0u8; 100]).unwrap();

        let repos = vec![repo.clone()];
        let found = find(&repos);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].size, 100);

        assert!(remove(&repo.join("dist"), &repos).is_err());
        assert!(remove(&root.join("target"), &repos).is_err());
        remove(&found[0].path, &repos).unwrap();
        assert!(!repo.join("target").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
