//! Gerenciador de repositórios: varre uma pasta, lê o estado de cada repo Git
//! e mostra as alterações do repo selecionado.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;

use crate::proc;

mod ui;

/// Até onde descer procurando pastas `.git`.
const MAX_DEPTH: usize = 3;

#[derive(Clone, Default)]
pub(crate) struct Repo {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) branch: String,
    pub(crate) dirty: usize,
    pub(crate) ahead: u32,
    pub(crate) behind: u32,
    pub(crate) last: String,
}

#[derive(Clone, Default)]
pub(crate) struct Changes {
    pub(crate) path: String,
    pub(crate) files: Vec<(String, String)>,
    pub(crate) commits: Vec<(String, String)>,
    pub(crate) branches: Vec<String>,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Scan {
    pub(crate) seq: u64,
    pub(crate) repos: Vec<Repo>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
}

pub(crate) struct Repos {
    pub(crate) root: String,
    pub(crate) selected: Option<PathBuf>,
    scan: Arc<Mutex<Scan>>,
    changes: Arc<Mutex<Option<Changes>>>,
    ctx: egui::Context,
}

impl Repos {
    pub(crate) fn new(ctx: egui::Context, root: String) -> Self {
        let repos = Self {
            root,
            selected: None,
            scan: Arc::new(Mutex::new(Scan::default())),
            changes: Arc::new(Mutex::new(None)),
            ctx,
        };
        repos.refresh();
        repos
    }

    pub(crate) fn refresh(&self) {
        let root = expand(&self.root);
        let slot = self.scan.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = slot.lock() {
            guard.loading = true;
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let seq = slot.lock().map(|g| g.seq + 1).unwrap_or(1);
            let (repos, error) = match scan(&root) {
                Ok(repos) => (repos, None),
                Err(err) => (Vec::new(), Some(format!("{err:#}"))),
            };
            if let Ok(mut guard) = slot.lock() {
                guard.seq = seq;
                guard.repos = repos;
                guard.error = error;
                guard.loading = false;
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn select(&mut self, repo: &Repo) {
        let path = repo.path.clone();
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        self.selected = Some(path.clone());
        self.load_changes(path);
    }

    pub(crate) fn reopen(&mut self) {
        if let Some(path) = self.selected.clone() {
            self.load_changes(path);
        }
    }

    fn load_changes(&mut self, path: PathBuf) {
        let slot = self.changes.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let changes = read_changes(&path);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(changes);
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        });
    }
}

fn expand(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(base) = directories::BaseDirs::new()
    {
        return base.home_dir().join(rest);
    }
    PathBuf::from(path)
}

fn scan(root: &Path) -> anyhow::Result<Vec<Repo>> {
    let mut found = Vec::new();
    walk(root, 0, &mut found)?;
    found.sort_by_key(|a| a.name.to_lowercase());
    Ok(found)
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Repo>) -> anyhow::Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    if dir.join(".git").exists() {
        out.push(read_repo(dir));
        // Um repositório pode conter outros (monorepo): continua descendo.
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !path.is_dir() || name.starts_with('.') {
            continue;
        }
        if matches!(
            name.as_str(),
            "node_modules" | "target" | "build" | "dist" | "vendor"
        ) {
            continue;
        }
        walk(&path, depth + 1, out)?;
    }
    Ok(())
}

fn read_repo(path: &Path) -> Repo {
    let mut repo = Repo {
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string()),
        path: path.to_path_buf(),
        branch: "—".to_string(),
        ..Repo::default()
    };
    let Ok(raw) = proc::run(
        "git",
        &[
            "-C",
            &path.display().to_string(),
            "status",
            "--porcelain=v2",
            "--branch",
        ],
    ) else {
        return repo;
    };
    for line in raw.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            repo.branch = head.to_string();
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut parts = ab.split_whitespace();
            repo.ahead = parts
                .next()
                .and_then(|v| v.trim_start_matches('+').parse().ok())
                .unwrap_or(0);
            repo.behind = parts
                .next()
                .and_then(|v| v.trim_start_matches('-').parse().ok())
                .unwrap_or(0);
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            repo.dirty += 1;
        }
    }
    repo.last = proc::run(
        "git",
        &[
            "-C",
            &path.display().to_string(),
            "log",
            "-1",
            "--format=%cr · %s",
        ],
    )
    .map(|text| text.trim().to_string())
    .unwrap_or_default();
    repo
}

fn read_changes(path: &Path) -> Changes {
    let mut changes = Changes {
        path: path.display().to_string(),
        ..Changes::default()
    };
    let dir = path.display().to_string();
    let status = proc::run("git", &["-C", &dir, "status", "--porcelain"]);
    match status {
        Ok(raw) => {
            for line in raw.lines() {
                if line.len() < 4 {
                    continue;
                }
                let code = line[..2].trim().to_string();
                let file = line[3..].to_string();
                changes.files.push((code, file));
            }
        }
        Err(err) => changes.error = Some(format!("{err:#}")),
    }
    if let Ok(raw) = proc::run("git", &["-C", &dir, "log", "-8", "--format=%h\t%cr\t%s"]) {
        for line in raw.lines() {
            let mut parts = line.splitn(3, '\t');
            let hash = parts.next().unwrap_or_default().to_string();
            let when = parts.next().unwrap_or_default().to_string();
            let subject = parts.next().unwrap_or_default().to_string();
            changes.commits.push((format!("{hash} · {when}"), subject));
        }
    }
    if let Ok(raw) = proc::run("git", &["-C", &dir, "branch", "--format=%(refname:short)"]) {
        changes.branches = raw
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_home_prefix() {
        let expanded = expand("~/dev");
        assert!(expanded.is_absolute());
        assert!(expanded.ends_with("dev"));
    }

    #[test]
    fn scans_a_temporary_repo() {
        let root = std::env::temp_dir().join(format!("devstation-repo-{}", std::process::id()));
        let repo = root.join("um");
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .output()
                .unwrap()
        };
        if !git(&["init", "-q"]).status.success() {
            return;
        }
        std::fs::write(repo.join("arquivo.txt"), "oi").unwrap();
        let repos = scan(&root).unwrap();
        let found = repos.iter().find(|r| r.name == "um").unwrap();
        assert_eq!(found.dirty, 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
