//! Gerenciador de repositórios: varre uma pasta, lê o estado de cada repo Git
//! e mostra as alterações do repo selecionado.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::proc;
use crate::ui::modals::ConfirmRequest;

mod clean;
mod github;
mod tasks;
mod ui;

/// Até onde descer procurando pastas `.git`.
const MAX_DEPTH: usize = 3;
const GITHUB: &str = "https://github.com/";

#[derive(Clone, Default)]
pub(crate) struct Repo {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) branch: String,
    pub(crate) dirty: usize,
    pub(crate) ahead: u32,
    pub(crate) behind: u32,
    pub(crate) last: String,
    pub(crate) compose: Option<String>,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Worktree {
    pub(crate) path: String,
    pub(crate) branch: String,
    /// Worktree principal do repositório: não pode ser removida.
    pub(crate) main: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Changes {
    pub(crate) path: String,
    pub(crate) files: Vec<(String, String)>,
    pub(crate) commits: Vec<(String, String)>,
    pub(crate) branches: Vec<String>,
    pub(crate) current: String,
    /// Branches já mergeadas em HEAD, sem a atual nem main/master.
    pub(crate) merged: Vec<String>,
    pub(crate) worktrees: Vec<Worktree>,
    /// Página do repo no GitHub, quando o `origin` aponta para lá.
    pub(crate) web: Option<String>,
    /// Última execução de CI da branch atual no GitHub.
    pub(crate) ci: Option<github::Run>,
    pub(crate) upstream: bool,
    pub(crate) ahead: u32,
    pub(crate) behind: u32,
    pub(crate) stashes: usize,
    /// just, npm, make e cargo encontrados no projeto.
    pub(crate) tasks: Vec<tasks::Task>,
    pub(crate) dir: String,
    pub(crate) compose: Option<String>,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Scan {
    pub(crate) seq: u64,
    pub(crate) repos: Vec<Repo>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Hit {
    pub(crate) file: String,
    pub(crate) line: u32,
    pub(crate) text: String,
}

#[derive(Clone, Default)]
pub(crate) struct Diff {
    pub(crate) file: String,
    pub(crate) text: String,
    pub(crate) loading: bool,
}

pub(crate) struct Repos {
    pub(crate) root: String,
    pub(crate) selected: Option<PathBuf>,
    scan: Arc<Mutex<Scan>>,
    changes: Arc<Mutex<Option<Changes>>>,
    message: Arc<Mutex<Option<String>>>,
    confirm: Option<ConfirmRequest>,
    pending: Option<ComposeJob>,
    /// Caminhos dos repos favoritos, mostrados no topo da lista.
    pub(crate) favorites: Vec<String>,
    pub(crate) github: github::GitHub,
    commit_msg: String,
    /// Comando do editor padrão, vindo de Configurações.
    pub(crate) editor: String,
    new_branch: String,
    filter: String,
    show_just: bool,
    show_clean: bool,
    show_work: bool,
    work_branch: String,
    work_path: String,
    /// Ação git aguardando confirmação (apagar branches, remover worktree).
    pending_git: Option<(String, Vec<Vec<String>>)>,
    /// Resultado da varredura de limpeza: None enquanto calcula.
    clean: Arc<Mutex<Option<Vec<clean::Candidate>>>>,
    clean_pick: std::collections::HashSet<PathBuf>,
    pending_clean: Option<Vec<PathBuf>>,
    /// Diff do arquivo clicado na lista de alterações.
    diff: Arc<Mutex<Option<Diff>>>,
    show_diff: bool,
    /// Busca de código do Ctrl+K: consulta e resultados em segundo plano.
    hits: Arc<Mutex<Vec<Hit>>>,
    hits_query: Arc<Mutex<String>>,
    ctx: egui::Context,
}

#[derive(Clone)]
struct ComposeJob {
    dir: String,
    file: String,
    down: bool,
}

impl Repos {
    pub(crate) fn new(ctx: egui::Context, root: String) -> Self {
        let repos = Self {
            root,
            selected: None,
            scan: Arc::new(Mutex::new(Scan::default())),
            changes: Arc::new(Mutex::new(None)),
            message: Arc::new(Mutex::new(None)),
            confirm: None,
            pending: None,
            favorites: Vec::new(),
            commit_msg: String::new(),
            editor: "code".to_string(),
            new_branch: String::new(),
            filter: String::new(),
            show_just: false,
            show_clean: false,
            show_work: false,
            work_branch: String::new(),
            work_path: String::new(),
            pending_git: None,
            clean: Arc::default(),
            clean_pick: Default::default(),
            pending_clean: None,
            diff: Arc::default(),
            show_diff: false,
            hits: Arc::default(),
            hits_query: Arc::default(),
            github: github::GitHub::new(ctx.clone()),
            ctx,
        };
        repos.refresh();
        repos.github.start_watcher();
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

    pub(crate) fn entries(&self) -> Vec<Repo> {
        self.scan
            .lock()
            .ok()
            .map(|guard| guard.repos.clone())
            .unwrap_or_default()
    }

    pub(crate) fn select_path(&mut self, path: &Path) {
        if let Some(repo) = self.entries().into_iter().find(|repo| repo.path == path) {
            self.select(&repo);
        }
    }

    pub(crate) fn select(&mut self, repo: &Repo) {
        let path = repo.path.clone();
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        self.selected = Some(path.clone());
        // Espaço novo: a leitura atrasada do repo anterior não aparece neste, e uma
        // confirmação aberta lá não roda aqui.
        self.changes = Arc::default();
        self.confirm = None;
        self.pending = None;
        self.pending_git = None;
        self.pending_clean = None;
        if let Ok(mut guard) = self.message.lock() {
            *guard = None;
        }
        self.load_changes(path);
    }

    pub(crate) fn reopen(&mut self) {
        if let Some(path) = self.selected.clone() {
            self.load_changes(path);
        }
    }

    pub(crate) fn ask_compose(&mut self, dir: &str, file: &str, down: bool) {
        let job = ComposeJob {
            dir: dir.to_string(),
            file: file.to_string(),
            down,
        };
        if !down {
            self.run_compose(job);
            return;
        }
        self.confirm = Some(ConfirmRequest {
            heading: "Derrubar os containers deste projeto?".to_string(),
            body: format!(
                "`docker compose -f {file} down` para e remove os containers e a rede \
                 do projeto em {dir}.\n\nVolumes e imagens são mantidos."
            ),
            action: "Derrubar".to_string(),
            danger: true,
        });
        self.pending = Some(job);
    }

    fn run_compose(&mut self, job: ComposeJob) {
        let message = self.message.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = message.lock() {
            *guard = Some(if job.down {
                "Derrubando containers…".to_string()
            } else {
                "Subindo containers…".to_string()
            });
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let compose_file = std::path::Path::new(&job.dir).join(&job.file);
            let file = compose_file.display().to_string();
            let args: Vec<&str> = if job.down {
                vec!["compose", "-f", &file, "down"]
            } else {
                vec!["compose", "-f", &file, "up", "-d"]
            };
            let text = if std::path::Path::new(&job.dir).is_dir() {
                match proc::run("docker", &args) {
                    Ok(_) => {
                        if job.down {
                            "Containers derrubados".to_string()
                        } else {
                            "Containers no ar".to_string()
                        }
                    }
                    Err(err) => format!("Falha: {err:#}"),
                }
            } else {
                format!("Pasta não encontrada: {}", job.dir)
            };
            if let Ok(mut guard) = message.lock() {
                *guard = Some(text);
            }
            ctx.request_repaint();
        });
    }

    /// Roda passos do git em sequência no repo aberto, depois relê o repo e a lista.
    pub(crate) fn run_git(&mut self, label: &str, steps: Vec<Vec<String>>) {
        self.run_git_then(label, steps, None);
    }

    /// Como `run_git`, e abre `url` no navegador se todos os passos derem certo.
    pub(crate) fn run_git_then(
        &mut self,
        label: &str,
        steps: Vec<Vec<String>>,
        url: Option<String>,
    ) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        let message = self.message.clone();
        let changes = self.changes.clone();
        let scan = self.scan.clone();
        let ctx = self.ctx.clone();
        let label = label.to_string();
        if let Ok(mut guard) = message.lock() {
            *guard = Some(format!("{label}…"));
        }
        std::thread::spawn(move || {
            let dir = path.display().to_string();
            let mut result = Ok(String::new());
            for step in &steps {
                let mut args = vec!["-C", dir.as_str()];
                args.extend(step.iter().map(String::as_str));
                result = proc::run("git", &args);
                if result.is_err() {
                    break;
                }
            }
            let text = match result {
                Ok(_) => {
                    if let Some(url) = &url {
                        github::open(url);
                    }
                    format!("{label}: ok")
                }
                Err(err) => format!("{label} falhou: {err:#}"),
            };
            let repo = read_repo(&path);
            if let Ok(mut guard) = message.lock() {
                *guard = Some(text);
            }
            if let Ok(mut guard) = scan.lock()
                && let Some(slot) = guard.repos.iter_mut().find(|r| r.path == path)
            {
                *slot = repo;
            }
            publish_changes(&path, &changes, &ctx);
        });
    }

    /// Roda a tarefa num terminal novo, na pasta do repo, esperando Enter ao fim.
    pub(crate) fn run_task(&mut self, dir: &str, task: &tasks::Task) {
        let args: Vec<&str> = task.args.iter().map(String::as_str).collect();
        let argv = proc::hold_open(&task.program, &args);
        let result = proc::spawn_in_terminal(&argv, Some(dir));
        self.say(format!(
            "{} {}: {}",
            task.group,
            task.label,
            result.unwrap_or_else(|e| e)
        ));
    }

    pub(crate) fn open_terminal(&mut self, dir: &str) {
        #[cfg(windows)]
        let shell = "powershell".to_string();
        #[cfg(not(windows))]
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "bash".to_string());
        let result = proc::spawn_in_terminal(&[shell], Some(dir));
        self.say(result.unwrap_or_else(|e| e));
    }

    pub(crate) fn open_editor(&mut self, dir: &str) {
        let result = proc::open_in_editor(&self.editor, dir);
        self.say(result.unwrap_or_else(|e| e));
    }

    /// Abre um arquivo na linha, usado pela busca de código do Ctrl+K.
    pub(crate) fn open_at(&mut self, file: &str, line: u32) {
        let result = proc::open_at(&self.editor, file, line);
        self.say(result.unwrap_or_else(|e| e));
    }

    /// Resultados de `rg` no repositório aberto; dispara a busca quando a
    /// consulta muda e devolve o último resultado pronto.
    pub(crate) fn code_hits(&mut self, query: &str) -> Vec<Hit> {
        let query = query.trim();
        let dir = self
            .selected
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| expand(&self.root).display().to_string());
        let changed = self
            .hits_query
            .lock()
            .map(|last| last.as_str() != query)
            .unwrap_or(false);
        if changed {
            if let Ok(mut guard) = self.hits_query.lock() {
                *guard = query.to_string();
            }
            if let Ok(mut guard) = self.hits.lock() {
                guard.clear();
            }
            if query.chars().count() >= 3 {
                let hits = self.hits.clone();
                let last = self.hits_query.clone();
                let ctx = self.ctx.clone();
                let needle = query.to_string();
                std::thread::spawn(move || {
                    let found = search_code(&dir, &needle);
                    let current = last.lock().map(|q| q.clone()).unwrap_or_default();
                    if current == needle {
                        if let Ok(mut guard) = hits.lock() {
                            *guard = found;
                        }
                        ctx.request_repaint();
                    }
                });
            }
        }
        self.hits.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn repo_paths(&self) -> Vec<PathBuf> {
        self.entries().into_iter().map(|r| r.path).collect()
    }

    pub(crate) fn scan_clean(&mut self) {
        let slot = self.clean.clone();
        let ctx = self.ctx.clone();
        let repos = self.repo_paths();
        self.clean_pick.clear();
        if let Ok(mut guard) = slot.lock() {
            *guard = None;
        }
        std::thread::spawn(move || {
            let found = clean::find(&repos);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(found);
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn ask_clean(&mut self, paths: Vec<PathBuf>, total: u64) {
        self.confirm = Some(ConfirmRequest {
            heading: format!("Apagar {} pasta(s)?", paths.len()),
            body: format!(
                "Libera {}. São pastas geradas (build, dependências, virtualenv) e \
                 voltam no próximo build ou install.",
                crate::format::fmt_bytes(total)
            ),
            action: "Apagar".to_string(),
            danger: true,
        });
        self.pending_clean = Some(paths);
    }

    fn run_clean(&mut self, paths: Vec<PathBuf>) {
        let repos = self.repo_paths();
        let message = self.message.clone();
        let slot = self.clean.clone();
        let ctx = self.ctx.clone();
        self.clean_pick.clear();
        self.say("Apagando…".to_string());
        std::thread::spawn(move || {
            let errors: Vec<String> = paths
                .iter()
                .filter_map(|p| clean::remove(p, &repos).err())
                .collect();
            let text = if errors.is_empty() {
                format!("Limpeza: {} pasta(s) apagada(s)", paths.len())
            } else {
                format!("Limpeza com falhas: {}", errors.join("; "))
            };
            let found = clean::find(&repos);
            if let Ok(mut guard) = message.lock() {
                *guard = Some(text);
            }
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(found);
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn ask_delete_merged(&mut self, branches: Vec<String>) {
        if branches.is_empty() {
            return;
        }
        let list: Vec<String> = branches.iter().take(8).cloned().collect();
        let mut body = list.join(", ");
        if branches.len() > list.len() {
            body.push_str(&format!(" e mais {}", branches.len() - list.len()));
        }
        body.push_str(
            ".\n\ngit branch -d só apaga as já mergeadas; branch não mergeada é recusada.",
        );
        self.confirm = Some(ConfirmRequest {
            heading: format!("Apagar {} branch(es) mergeada(s)?", branches.len()),
            body,
            action: "Apagar".to_string(),
            danger: true,
        });
        let mut args = vec!["branch".to_string(), "-d".to_string()];
        args.extend(branches);
        self.pending_git = Some(("Apagar branches".to_string(), vec![args]));
    }

    pub(crate) fn ask_worktree_remove(&mut self, path: &str) {
        self.confirm = Some(ConfirmRequest {
            heading: "Remover esta worktree?".to_string(),
            body: format!(
                "git worktree remove {path}\n\nApaga a pasta da worktree; a branch continua existindo. \
                 Com alterações não commitadas o git recusa e nada é apagado."
            ),
            action: "Remover".to_string(),
            danger: true,
        });
        self.pending_git = Some((
            "Remover worktree".to_string(),
            vec![vec![
                "worktree".to_string(),
                "remove".to_string(),
                path.to_string(),
            ]],
        ));
    }

    pub(crate) fn create_worktree(&mut self, repo_dir: &str, branch: &str, path: &str) {
        let branch = branch.trim();
        let path = path.trim();
        let valid = |text: &str| !text.starts_with('-') && !text.contains(char::is_whitespace);
        if branch.is_empty() || !valid(branch) || (!path.is_empty() && !valid(path)) {
            self.say("Branch ou caminho inválido".to_string());
            return;
        }
        let target = if path.is_empty() {
            directories::BaseDirs::new()
                .map(|base| {
                    let repo = Path::new(repo_dir)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "repo".to_string());
                    base.home_dir()
                        .join("worktrees")
                        .join(format!("{repo}-{branch}"))
                        .display()
                        .to_string()
                })
                .unwrap_or_else(|| format!("worktrees/{branch}"))
        } else {
            expand(path).display().to_string()
        };
        self.show_work = false;
        self.run_git(
            "Nova worktree",
            vec![vec![
                "worktree".to_string(),
                "add".to_string(),
                "-b".to_string(),
                branch.to_string(),
                target,
            ]],
        );
    }

    /// Abre a janela de diff de um arquivo, lendo em thread.
    pub(crate) fn load_diff(&mut self, file: &str, staged: bool, untracked: bool) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        let slot = self.diff.clone();
        let ctx = self.ctx.clone();
        let file = file.to_string();
        self.show_diff = true;
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(Diff {
                file: file.clone(),
                text: String::new(),
                loading: true,
            });
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let dir = path.display().to_string();
            let text = if untracked {
                std::fs::read_to_string(path.join(&file))
                    .map(|raw| {
                        raw.lines()
                            .take(600)
                            .map(|line| format!("+{line}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_else(|err| format!("Falha ao ler {file}: {err}"))
            } else {
                let mut args: Vec<String> =
                    vec!["-C".into(), dir, "diff".into(), "--no-color".into()];
                if staged {
                    args.push("--cached".into());
                }
                args.extend(["--".into(), file.clone()]);
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                proc::run("git", &refs)
                    .map(|raw| {
                        if raw.trim().is_empty() {
                            "Sem diferenças registradas".to_string()
                        } else {
                            raw
                        }
                    })
                    .unwrap_or_else(|err| format!("{err:#}"))
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(Diff {
                    file,
                    text,
                    loading: false,
                });
            }
            ctx.request_repaint();
        });
    }

    /// Descarta as alterações não commitadas de um arquivo; pede confirmação.
    pub(crate) fn ask_discard(&mut self, file: &str, staged: bool) {
        self.confirm = Some(ConfirmRequest {
            heading: "Descartar as alterações deste arquivo?".to_string(),
            body: format!(
                "{file}\n\nO conteúdo volta para o último commit; o que não foi commitado é perdido."
            ),
            action: "Descartar".to_string(),
            danger: true,
        });
        let mut steps = Vec::new();
        if staged {
            steps.push(vec![
                "restore".to_string(),
                "--staged".to_string(),
                "--".to_string(),
                file.to_string(),
            ]);
        }
        steps.push(vec![
            "restore".to_string(),
            "--".to_string(),
            file.to_string(),
        ]);
        self.pending_git = Some(("Descartar".to_string(), steps));
    }

    fn say(&self, text: String) {
        if let Ok(mut guard) = self.message.lock() {
            *guard = Some(text);
        }
    }

    fn load_changes(&mut self, path: PathBuf) {
        let slot = self.changes.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            publish_changes(&path, &slot, &ctx);
        });
    }
}

/// Mostra o que é local na hora; o CI vem da rede e entra depois.
fn publish_changes(path: &Path, slot: &Mutex<Option<Changes>>, ctx: &egui::Context) {
    let changes = read_changes(path);
    let (web, branch) = (changes.web.clone(), changes.current.clone());
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(changes);
    }
    ctx.request_repaint();
    let Some(repo) = web.as_deref().and_then(|w| w.strip_prefix(GITHUB)) else {
        return;
    };
    if branch.is_empty() {
        return;
    }
    let ci = github::last_run(repo, &branch);
    if let Ok(mut guard) = slot.lock()
        && let Some(changes) = guard.as_mut().filter(|c| c.current == branch)
    {
        changes.ci = ci;
    }
    ctx.request_repaint();
}

pub(crate) fn expand(path: &str) -> PathBuf {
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
    repo.compose = compose_file(path).map(|name| name.to_string());
    let Ok(raw) = proc::run(
        "git",
        &[
            "-C",
            &path.display().to_string(),
            "status",
            "--porcelain=v2",
            "--no-renames",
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

/// Nome do arquivo Compose na raiz do repositório, se existir.
fn compose_file(path: &Path) -> Option<&'static str> {
    [
        "compose.yml",
        "compose.yaml",
        "docker-compose.yml",
        "docker-compose.yaml",
    ]
    .into_iter()
    .find(|name| path.join(name).is_file())
}

fn search_code(dir: &str, needle: &str) -> Vec<Hit> {
    let Ok(raw) = proc::run(
        "rg",
        &[
            "--json",
            "--max-count",
            "5",
            "--max-filesize",
            "1M",
            "--",
            needle,
            dir,
        ],
    ) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for line in raw.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value["type"] != "match" {
            continue;
        }
        let data = &value["data"];
        let Some(file) = data["path"]["text"].as_str() else {
            continue;
        };
        let line_no = data["line_number"].as_u64().unwrap_or(1).max(1) as u32;
        let text = data["lines"]["text"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string();
        hits.push(Hit {
            file: file.to_string(),
            line: line_no,
            text: elide(&text, 90),
        });
        if hits.len() >= 20 {
            break;
        }
    }
    hits
}

fn elide(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    text.chars().take(max).collect::<String>() + "…"
}

fn read_changes(path: &Path) -> Changes {
    let mut changes = Changes {
        path: path.display().to_string(),
        dir: path.display().to_string(),
        compose: compose_file(path).map(|name| name.to_string()),
        ..Changes::default()
    };
    let dir = path.display().to_string();
    let status = proc::run(
        "git",
        &["-C", &dir, "status", "--porcelain", "--no-renames", "-z"],
    );
    match status {
        Ok(raw) => changes.files = parse_status(&raw),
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
    if let Ok(raw) = proc::run("git", &["-C", &dir, "branch", "--show-current"]) {
        changes.current = raw.trim().to_string();
    }
    if let Ok(raw) = proc::run("git", &["-C", &dir, "remote", "get-url", "origin"]) {
        changes.web = github_web(raw.trim());
    }
    if let Ok(raw) = proc::run(
        "git",
        &[
            "-C",
            &dir,
            "rev-list",
            "--left-right",
            "--count",
            "HEAD...@{upstream}",
        ],
    ) {
        changes.upstream = true;
        let mut parts = raw.split_whitespace().map(|n| n.parse().unwrap_or(0));
        changes.ahead = parts.next().unwrap_or(0);
        changes.behind = parts.next().unwrap_or(0);
    }
    if let Ok(raw) = proc::run("git", &["-C", &dir, "stash", "list"]) {
        changes.stashes = raw.lines().count();
    }
    changes.tasks = tasks::discover(path);
    if let Ok(raw) = proc::run("git", &["-C", &dir, "branch", "--format=%(refname:short)"]) {
        changes.branches = raw
            .lines()
            .map(str::trim)
            // "(HEAD detached at …)" não é uma branch.
            .filter(|line| !line.is_empty() && !line.starts_with('('))
            .map(str::to_string)
            .collect();
    }
    changes.worktrees = read_worktrees(&dir);
    if let Ok(raw) = proc::run(
        "git",
        &[
            "-C",
            &dir,
            "branch",
            "--merged",
            "HEAD",
            "--format=%(refname:short)",
        ],
    ) {
        changes.merged = filter_merged(&raw, &changes.current);
        // O git não apaga branch aberta em outra worktree.
        let trees = &changes.worktrees;
        changes
            .merged
            .retain(|branch| !trees.iter().any(|tree| &tree.branch == branch));
    }
    changes
}

/// `status --porcelain -z`: "XY caminho\0", com o caminho sem aspas nem escapes
/// (sem o `-z`, nomes com acento viriam como "\303\247").
fn parse_status(raw: &str) -> Vec<(String, String)> {
    raw.split('\0')
        .filter_map(|entry| Some((entry.get(..2)?.to_string(), entry.get(3..)?.to_string())))
        .collect()
}

fn read_worktrees(dir: &str) -> Vec<Worktree> {
    proc::run("git", &["-C", dir, "worktree", "list", "--porcelain"])
        .map(|raw| parse_worktrees(&raw))
        .unwrap_or_default()
}

/// Blocos separados por linha em branco: `worktree <caminho>` e
/// `branch refs/heads/<nome>`; o primeiro é a worktree principal.
fn parse_worktrees(raw: &str) -> Vec<Worktree> {
    let mut out: Vec<Worktree> = Vec::new();
    for block in raw.split("\n\n") {
        let path = block
            .lines()
            .find_map(|line| line.strip_prefix("worktree ").map(str::to_string));
        let branch = block
            .lines()
            .find_map(|line| line.strip_prefix("branch refs/heads/").map(str::to_string))
            .unwrap_or_default();
        if let Some(path) = path {
            let main = out.is_empty();
            out.push(Worktree { path, branch, main });
        }
    }
    out
}

/// `git branch --merged HEAD`: tira a branch atual e main/master, que não podem
/// ser apagadas por engano.
fn filter_merged(raw: &str, current: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|branch| {
            !branch.is_empty()
                && !branch.starts_with('(')
                && *branch != current
                && !matches!(*branch, "main" | "master")
        })
        .map(str::to_string)
        .collect()
}

/// `git@github.com:dono/repo.git` ou `https://github.com/dono/repo` → URL web.
fn github_web(remote: &str) -> Option<String> {
    let rest = remote
        .strip_prefix("git@github.com:")
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))
        .or_else(|| remote.strip_prefix("https://github.com/"))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    (rest.split('/').count() == 2).then(|| format!("https://github.com/{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_web_from_remotes() {
        let want = Some("https://github.com/a/b".to_string());
        assert_eq!(github_web("git@github.com:a/b.git"), want);
        assert_eq!(github_web("https://github.com/a/b"), want);
        assert_eq!(github_web("ssh://git@github.com/a/b.git"), want);
        assert_eq!(github_web("https://gitlab.com/a/b"), None);
    }

    #[test]
    fn detects_compose_file() {
        let dir = std::env::temp_dir().join(format!("devstation-compose-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(compose_file(&dir), None);
        std::fs::write(dir.join("compose.yaml"), "services: {}").unwrap();
        assert_eq!(compose_file(&dir), Some("compose.yaml"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_worktree_list() {
        let raw = "worktree /home/u/repo\nHEAD abc\nbranch refs/heads/main\n\n\
                   worktree /home/u/wt/feat\nHEAD def\nbranch refs/heads/feat\n\n\
                   worktree /home/u/wt/detached\nHEAD 012\n";
        let trees = parse_worktrees(raw);
        assert_eq!(trees.len(), 3);
        assert_eq!(trees[0].path, "/home/u/repo");
        assert_eq!(trees[0].branch, "main");
        assert!(trees[0].main);
        assert_eq!(trees[1].branch, "feat");
        assert!(!trees[1].main);
        assert_eq!(trees[2].branch, "");
    }

    #[test]
    fn merged_branches_skip_current_and_default() {
        let raw = "(HEAD detached at 1a2b3c4)\nfeat/a\nmain\nmaster\ncurrent\nfeat/b\n";
        assert_eq!(filter_merged(raw, "current"), vec!["feat/a", "feat/b"]);
    }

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

        git(&["add", "."]);
        git(&[
            "-c",
            "user.name=x",
            "-c",
            "user.email=x@x",
            "commit",
            "-qm",
            "a",
        ]);
        git(&["mv", "arquivo.txt", "configuração nova.txt"]);
        let pair = |code: &str, file: &str| (code.to_string(), file.to_string());
        assert_eq!(
            read_changes(&repo).files,
            vec![
                pair("D ", "arquivo.txt"),
                pair("A ", "configuração nova.txt")
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
