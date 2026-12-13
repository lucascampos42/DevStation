//! Aba GitHub: lista os repositórios da conta via `gh` e mostra PRs e issues
//! abertos do escolhido. Tudo roda em thread; a UI só lê o último resultado.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Frame, Label, Margin, Response, RichText, Sense, Ui, Vec2};
use serde::{Deserialize, Serialize};

use crate::proc;
use crate::settings::WatchConfig;
use crate::theme;
use crate::ui::widgets::{pill, section_title, tabs};

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GhRepo {
    name_with_owner: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    is_private: bool,
    #[serde(default)]
    updated_at: String,
}

#[derive(Deserialize, Serialize, Clone, Default)]
struct Author {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize, Serialize, Clone)]
struct Tag {
    name: String,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Pr {
    number: u64,
    title: String,
    #[serde(default)]
    author: Author,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    head_ref_name: String,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default)]
    updated_at: String,
    url: String,
    #[serde(default)]
    status_check_rollup: Vec<Check>,
}

/// Um item do `statusCheckRollup`: CheckRun usa status/conclusion; StatusContext usa state.
#[derive(Deserialize, Serialize, Clone, Default)]
struct Check {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ci {
    Ok,
    Failed,
    Running,
}

impl Ci {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Ci::Ok => "CI ok",
            Ci::Failed => "CI falhou",
            Ci::Running => "CI rodando",
        }
    }

    pub(crate) fn color(self) -> egui::Color32 {
        match self {
            Ci::Ok => theme::accent(),
            Ci::Failed => theme::danger(),
            Ci::Running => theme::dim(),
        }
    }
}

const FAILED: [&str; 6] = [
    "FAILURE",
    "TIMED_OUT",
    "STARTUP_FAILURE",
    "CANCELLED",
    "ACTION_REQUIRED",
    "ERROR",
];

fn rollup(checks: &[Check]) -> Option<Ci> {
    if checks.is_empty() {
        return None;
    }
    let up = |v: &Option<String>| v.as_deref().unwrap_or_default().to_uppercase();
    if checks.iter().any(|c| {
        FAILED.contains(&up(&c.conclusion).as_str()) || FAILED.contains(&up(&c.state).as_str())
    }) {
        return Some(Ci::Failed);
    }
    let pending = checks.iter().any(|c| {
        (c.status.is_some() && up(&c.status) != "COMPLETED")
            || matches!(up(&c.state).as_str(), "PENDING" | "EXPECTED")
    });
    Some(if pending { Ci::Running } else { Ci::Ok })
}

/// Uma execução do GitHub Actions (`gh run list`).
#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Run {
    database_id: u64,
    #[serde(default)]
    display_title: String,
    #[serde(default)]
    workflow_name: String,
    #[serde(default)]
    head_branch: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    created_at: String,
}

impl Run {
    pub(crate) fn ci(&self) -> Ci {
        if self.status != "completed" {
            Ci::Running
        } else if matches!(
            self.conclusion.as_deref(),
            Some("success" | "skipped" | "neutral")
        ) {
            Ci::Ok
        } else {
            Ci::Failed
        }
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn workflow(&self) -> &str {
        &self.workflow_name
    }
}

const RUN_FIELDS: &str =
    "databaseId,displayTitle,workflowName,headBranch,status,conclusion,url,createdAt";

/// Última execução de CI de uma branch (`dono/nome`), se o gh conseguir dizer.
/// Memoriza por 60 s: a tela reabre o mesmo repositório muitas vezes.
pub(crate) fn last_run(repo: &str, branch: &str) -> Option<Run> {
    let key = (repo.to_string(), branch.to_string());
    let cache = runs_cache();
    if let Ok(guard) = cache.lock()
        && let Some((at, run)) = guard.get(&key)
        && at.elapsed() < Duration::from_secs(60)
    {
        return run.clone();
    }
    let run = gh_json::<Vec<Run>>(&[
        "run", "list", "-R", repo, "--branch", branch, "--limit", "1", "--json", RUN_FIELDS,
    ])
    .ok()?
    .into_iter()
    .next();
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, (Instant::now(), run.clone()));
    }
    run
}

type RunCache = Mutex<HashMap<(String, String), (Instant, Option<Run>)>>;

fn runs_cache() -> &'static RunCache {
    static CACHE: OnceLock<RunCache> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Issue {
    number: u64,
    title: String,
    #[serde(default)]
    author: Author,
    #[serde(default)]
    labels: Vec<Tag>,
    #[serde(default)]
    updated_at: String,
    url: String,
}

#[derive(Clone)]
struct Detail {
    repo: String,
    prs: Result<Vec<Pr>, String>,
    issues: Result<Vec<Issue>, String>,
    runs: Result<Vec<Run>, String>,
}

#[derive(Default)]
struct State {
    repos: Option<Result<Vec<GhRepo>, String>>,
    loading_repos: bool,
    detail: Option<Detail>,
    loading_detail: bool,
    /// Último repo pedido; respostas atrasadas de outro repo são descartadas.
    wanted: String,
    /// Dono da última lista pedida ("" = minha conta), pelo mesmo motivo.
    wanted_owner: String,
    /// Organizações a que o usuário pertence, segundo `gh api user/orgs`.
    detected: Vec<String>,
    /// Último resultado bom de cada consulta, também gravado em disco.
    cache: Cache,
}

/// Mostrado na hora ao abrir um dono ou projeto; a consulta nova roda por trás.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Cache {
    repos: HashMap<String, Vec<GhRepo>>,
    details: HashMap<String, CachedDetail>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
struct CachedDetail {
    prs: Vec<Pr>,
    issues: Vec<Issue>,
    runs: Vec<Run>,
}

fn cache_path() -> Option<std::path::PathBuf> {
    Some(
        directories::BaseDirs::new()?
            .cache_dir()
            .join("devstation")
            .join("github.json"),
    )
}

impl Cache {
    fn load() -> Self {
        cache_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default()
    }

    /// Grava ao lado e troca, para um crash não deixar JSON pela metade.
    fn save(&self) {
        let Some(path) = cache_path() else {
            return;
        };
        let Ok(raw) = serde_json::to_vec(self) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }
}

const FIRST_PAGE: usize = 20;
const FULL_LIST: usize = 200;

fn fetch_repos(owner: &str, limit: usize) -> Result<Vec<GhRepo>, String> {
    let limit = limit.to_string();
    let mut args = vec!["repo", "list"];
    if !owner.is_empty() {
        args.push(owner);
    }
    args.extend([
        "--limit",
        &limit,
        "--json",
        "nameWithOwner,description,isPrivate,updatedAt",
    ]);
    gh_json::<Vec<GhRepo>>(&args)
}

/// Guarda a lista completa no cache (e no disco) e, se esse dono estiver na
/// tela, mostra. `finish` encerra o "atualizando…" do dono atual.
fn store_repos(
    state: &Arc<Mutex<State>>,
    owner: &str,
    fresh: Result<Vec<GhRepo>, String>,
    finish: bool,
) {
    let mut save = None;
    if let Ok(mut guard) = state.lock() {
        if let Ok(list) = &fresh {
            guard.cache.repos.insert(owner.to_string(), list.clone());
            save = Some(guard.cache.clone());
        }
        if guard.wanted_owner == owner && (finish || fresh.is_ok()) {
            let result = or_cached(fresh, guard.cache.repos.get(owner));
            guard.repos = Some(result);
            if finish {
                guard.loading_repos = false;
            }
        }
    }
    if let Some(cache) = save {
        cache.save();
    }
}

/// Resultado novo quando deu certo; se falhou e há cache, mantém o cache.
fn or_cached<T: Clone>(fresh: Result<T, String>, cached: Option<&T>) -> Result<T, String> {
    match (fresh, cached) {
        (Err(_), Some(old)) => Ok(old.clone()),
        (result, _) => result,
    }
}

pub(crate) struct GitHub {
    state: Arc<Mutex<State>>,
    selected: Option<String>,
    filter: String,
    started: bool,
    /// Organizações salvas nas preferências.
    pub(crate) orgs: Vec<String>,
    /// `dono/nome` favoritos, mostrados no topo da lista.
    pub(crate) favorites: Vec<String>,
    /// 0 = minha conta; i + 1 = `orgs[i]`.
    owner: usize,
    new_org: String,
    show_settings: bool,
    /// Lida pela thread de verificação a cada volta.
    watch: Arc<Mutex<WatchConfig>>,
    watch_status: Arc<Mutex<String>>,
    ctx: egui::Context,
}

impl GitHub {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let state = State {
            cache: Cache::load(),
            ..State::default()
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            selected: None,
            filter: String::new(),
            started: false,
            orgs: Vec::new(),
            favorites: Vec::new(),
            owner: 0,
            new_org: String::new(),
            show_settings: false,
            watch: Arc::default(),
            watch_status: Arc::default(),
            ctx,
        }
    }

    /// Liga a thread de verificação; fica ociosa enquanto os avisos estão desligados.
    pub(crate) fn start_watcher(&self) {
        spawn_watcher(self.watch.clone(), self.watch_status.clone());
    }

    pub(crate) fn watch_config(&self) -> WatchConfig {
        self.watch.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub(crate) fn set_watch_config(&self, config: WatchConfig) {
        if let Ok(mut guard) = self.watch.lock() {
            *guard = config;
        }
    }

    fn edit_watch(&self, edit: impl FnOnce(&mut WatchConfig)) {
        if let Ok(mut guard) = self.watch.lock() {
            edit(&mut guard);
        }
    }

    pub(crate) fn refresh(&mut self) {
        if !self.started {
            self.detect_orgs();
        }
        let first = !self.started;
        self.started = true;
        self.load_repos();
        if first {
            self.prefetch_owners();
        }
        if let Some(repo) = self.selected.clone() {
            self.load_detail(repo);
        }
    }

    fn detect_orgs(&self) {
        let state = self.state.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let orgs = proc::run("gh", &["api", "user/orgs", "--jq", ".[].login"])
                .map(|text| text.lines().map(str::to_string).collect())
                .unwrap_or_default();
            if let Ok(mut guard) = state.lock() {
                guard.detected = orgs;
            }
            ctx.request_repaint();
        });
    }

    fn owner_name(&self) -> String {
        self.owner
            .checked_sub(1)
            .and_then(|i| self.orgs.get(i).cloned())
            .unwrap_or_default()
    }

    fn load_repos(&self) {
        let state = self.state.clone();
        let ctx = self.ctx.clone();
        let owner = self.owner_name();
        let cached = if let Ok(mut guard) = state.lock() {
            guard.loading_repos = true;
            guard.wanted_owner = owner.clone();
            guard.repos = guard.cache.repos.get(&owner).cloned().map(Ok);
            guard.repos.is_some()
        } else {
            false
        };
        std::thread::spawn(move || {
            // Sem cache, mostra logo os 20 mais recentes e depois completa a lista.
            if !cached && let Ok(first) = fetch_repos(&owner, FIRST_PAGE) {
                if let Ok(mut guard) = state.lock()
                    && guard.wanted_owner == owner
                    && guard.repos.is_none()
                {
                    guard.repos = Some(Ok(first));
                }
                ctx.request_repaint();
            }
            store_repos(&state, &owner, fetch_repos(&owner, FULL_LIST), true);
            ctx.request_repaint();
        });
    }

    /// Aquece o cache dos outros donos, um por vez, para a troca ser instantânea.
    fn prefetch_owners(&self) {
        let state = self.state.clone();
        let current = self.owner_name();
        let owners: Vec<String> = std::iter::once(String::new())
            .chain(self.orgs.iter().cloned())
            .filter(|owner| *owner != current)
            .collect();
        std::thread::spawn(move || {
            for owner in owners {
                store_repos(&state, &owner, fetch_repos(&owner, FULL_LIST), false);
            }
        });
    }

    fn load_detail(&self, repo: String) {
        let state = self.state.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = state.lock() {
            guard.loading_detail = true;
            guard.wanted = repo.clone();
            if let Some(cached) = guard.cache.details.get(&repo).cloned() {
                guard.detail = Some(Detail {
                    repo: repo.clone(),
                    prs: Ok(cached.prs),
                    issues: Ok(cached.issues),
                    runs: Ok(cached.runs),
                });
            }
        }
        std::thread::spawn(move || {
            // As três consultas são independentes: em paralelo, o tempo é o da mais lenta.
            let (prs, runs, issues) = std::thread::scope(|scope| {
                let runs = scope.spawn(|| {
                    gh_json::<Vec<Run>>(&[
                        "run", "list", "-R", &repo, "--limit", "10", "--json", RUN_FIELDS,
                    ])
                });
                let issues = scope.spawn(|| {
                    gh_json::<Vec<Issue>>(&[
                        "issue",
                        "list",
                        "-R",
                        &repo,
                        "--limit",
                        "100",
                        "--json",
                        "number,title,author,labels,updatedAt,url",
                    ])
                });
                let prs = gh_json::<Vec<Pr>>(&[
                    "pr",
                    "list",
                    "-R",
                    &repo,
                    "--limit",
                    "50",
                    "--json",
                    "number,title,author,isDraft,headRefName,reviewDecision,updatedAt,url,statusCheckRollup",
                ]);
                let lost = "consulta interrompida".to_string();
                (
                    prs,
                    runs.join().unwrap_or_else(|_| Err(lost.clone())),
                    issues.join().unwrap_or(Err(lost)),
                )
            });
            let mut save = None;
            if let Ok(mut guard) = state.lock() {
                let old = guard.cache.details.get(&repo).cloned();
                let prs = or_cached(prs, old.as_ref().map(|c| &c.prs));
                let issues = or_cached(issues, old.as_ref().map(|c| &c.issues));
                let runs = or_cached(runs, old.as_ref().map(|c| &c.runs));
                if let (Ok(p), Ok(i), Ok(r)) = (&prs, &issues, &runs) {
                    let fresh = CachedDetail {
                        prs: p.clone(),
                        issues: i.clone(),
                        runs: r.clone(),
                    };
                    guard.cache.details.insert(repo.clone(), fresh);
                    save = Some(guard.cache.clone());
                }
                if guard.wanted == repo {
                    guard.detail = Some(Detail {
                        repo,
                        prs,
                        issues,
                        runs,
                    });
                    guard.loading_detail = false;
                }
            }
            if let Some(cache) = save {
                cache.save();
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        if !self.started {
            self.refresh();
        }
        let (repos, loading_repos, detail, loading_detail, detected) = match self.state.lock() {
            Ok(guard) => (
                guard.repos.clone(),
                guard.loading_repos,
                guard.detail.clone(),
                guard.loading_detail,
                guard.detected.clone(),
            ),
            Err(_) => return,
        };

        let watch = self.watch_config();

        // Barra: seletor de dono à esquerda, estado dos avisos e Configurar à direita.
        let mut owner_changed = false;
        Frame::new()
            .inner_margin(Margin::symmetric(22, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut labels = vec!["Minha conta".to_string()];
                    labels.extend(self.orgs.iter().cloned());
                    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                    let before = self.owner;
                    tabs(ui, &refs, &mut self.owner);
                    owner_changed = before != self.owner;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Organizações")
                                        .font(theme::ui(12.5))
                                        .color(theme::accent()),
                                )
                                .fill(theme::lit(ui, theme::accent_soft()))
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(8),
                            )
                            .on_hover_text("Adicionar ou remover organizações")
                            .clicked()
                        {
                            self.show_settings = true;
                        }
                        if watch.enabled {
                            pill(
                                ui,
                                &format!("avisos ligados · {} projetos", watch.repos.len()),
                                theme::accent(),
                                theme::accent_soft(),
                            );
                        } else {
                            pill(ui, "avisos desligados", theme::faint(), theme::hover());
                        }
                    });
                });
            });
        if self.show_settings {
            owner_changed |= self.settings_window(ui.ctx(), &detected);
        }
        if owner_changed {
            self.selected = None;
            self.load_repos();
        }

        let mut pick = None;
        egui::Panel::left("gh-list")
            .resizable(true)
            .default_size(400.0)
            .min_size(330.0)
            .max_size(620.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: 14,
                                right: 14,
                                top: 10,
                                bottom: 12,
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(super::ui::button("Atualizar", false))
                                                .clicked()
                                            {
                                                self.refresh();
                                            }
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.filter)
                                                    .hint_text("Pesquisar projetos…")
                                                    .font(theme::ui(12.5))
                                                    .desired_width(f32::INFINITY),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(8.0);
                                match &repos {
                                    None => faint(ui, "carregando…"),
                                    Some(Err(err)) => error(ui, err),
                                    Some(Ok(list)) => {
                                        if loading_repos {
                                            faint(ui, "atualizando…");
                                        }
                                        let filter = self.filter.to_lowercase();
                                        let mut toggle = None;
                                        for repo in
                                            super::ui::favorites_first(list, &self.favorites, |r| {
                                                r.name_with_owner.clone()
                                            })
                                            .into_iter()
                                            .filter(
                                                |r| {
                                                    r.name_with_owner
                                                        .to_lowercase()
                                                        .contains(&filter)
                                                },
                                            )
                                        {
                                            let name = &repo.name_with_owner;
                                            let selected =
                                                self.selected.as_deref() == Some(name.as_str());
                                            let watched = watch.repos.contains(name);
                                            let fav = self.favorites.contains(name);
                                            let (response, star_clicked) =
                                                repo_row(ui, repo, selected, watched, fav);
                                            if star_clicked {
                                                toggle = Some(name.clone());
                                            } else if response.clicked() {
                                                pick = Some(name.clone());
                                            }
                                            ui.add_space(2.0);
                                        }
                                        if let Some(name) = toggle {
                                            super::ui::toggle_favorite(&mut self.favorites, name);
                                        }
                                    }
                                }
                            });
                    });
            });
        if let Some(repo) = pick
            && self.selected.as_ref() != Some(&repo)
        {
            self.selected = Some(repo.clone());
            self.load_detail(repo);
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(28, 16))
                    .show(ui, |ui| {
                        let Some(selected) = &self.selected else {
                            ui.vertical_centered(|ui| {
                                ui.add_space(80.0);
                                ui.label(
                                    RichText::new("Escolha um projeto")
                                        .font(theme::display(19.0))
                                        .color(theme::dim()),
                                );
                                faint(ui, "PRs e issues abertos aparecem aqui.");
                            });
                            return;
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(selected)
                                    .font(theme::display(21.0))
                                    .color(theme::text()),
                            );
                            if loading_detail {
                                pill(ui, "carregando…", theme::dim(), theme::hover());
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Abrir na web").clicked() {
                                        open(&format!("https://github.com/{selected}"));
                                    }
                                    let watched = watch.repos.contains(selected);
                                    let (label, fg, bg) = if watched {
                                        ("Observando", theme::accent(), theme::accent_soft())
                                    } else {
                                        ("Observar", theme::text(), theme::raised())
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(label)
                                                    .font(theme::ui(12.5))
                                                    .color(fg),
                                            )
                                            .fill(theme::lit(ui, bg))
                                            .corner_radius(8),
                                        )
                                        .on_hover_text("Avisar no sistema sobre PRs e issues novos")
                                        .clicked()
                                    {
                                        let repo = selected.clone();
                                        self.edit_watch(|c| {
                                            if watched {
                                                c.repos.retain(|r| *r != repo);
                                            } else {
                                                c.repos.push(repo);
                                            }
                                        });
                                    }
                                },
                            );
                        });
                        ui.add_space(12.0);
                        let Some(detail) = detail.filter(|d| &d.repo == selected) else {
                            return;
                        };
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                prs_section(ui, &detail.prs);
                                ui.add_space(18.0);
                                runs_section(ui, &detail.runs);
                                ui.add_space(18.0);
                                issues_section(ui, &detail.issues);
                            });
                    });
            });
    }
}

impl GitHub {
    /// Painel para adicionar/remover organizações. Devolve true se o dono
    /// selecionado deixou de existir e a lista precisa recarregar.
    fn manage_orgs(&mut self, ui: &mut Ui, detected: &[String]) -> bool {
        let mut changed = false;
        {
            {
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.new_org)
                            .hint_text("nome da organização (ex.: rust-lang)")
                            .font(theme::mono(12.0))
                            .desired_width(280.0),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Adicionar").clicked() || enter {
                        let name = self.new_org.trim().to_string();
                        self.add_org(name);
                        self.new_org.clear();
                    }
                });
                let suggestions: Vec<&String> =
                    detected.iter().filter(|o| !self.orgs.contains(o)).collect();
                if !suggestions.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        faint(ui, "Suas organizações:");
                        for org in suggestions {
                            if ui.button(format!("+ {org}")).clicked() {
                                self.add_org(org.clone());
                            }
                        }
                    });
                }
                if !self.orgs.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        faint(ui, "Salvas:");
                        let mut remove = None;
                        for (i, org) in self.orgs.iter().enumerate() {
                            if ui
                                .button(format!("{org} ×"))
                                .on_hover_text("Remover")
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        }
                        if let Some(i) = remove {
                            self.orgs.remove(i);
                            if self.owner == i + 1 {
                                self.owner = 0;
                                changed = true;
                            } else if self.owner > i + 1 {
                                self.owner -= 1;
                            }
                        }
                    });
                }
            }
        }
        changed
    }

    /// Popup de organizações. Devolve true se o dono selecionado sumiu.
    fn settings_window(&mut self, ctx: &egui::Context, detected: &[String]) -> bool {
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Organizações do GitHub")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                changed = self.manage_orgs(ui, detected);
                ui.add_space(10.0);
                faint(
                    ui,
                    "Notificações ficam em Configurações, no menu da esquerda.",
                );
            });
        if !open {
            self.show_settings = false;
        }
        changed
    }

    /// Seção de avisos do GitHub, desenhada na tela de Configurações.
    pub(crate) fn notifications_ui(&self, ui: &mut Ui) {
        let watch = self.watch_config();
        let mut config = watch.clone();
        let status = self
            .watch_status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        ui.checkbox(
            &mut config.enabled,
            "Avisar no sistema sobre novidades do GitHub",
        );
        ui.add_enabled_ui(config.enabled, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut config.prs, "PRs novos");
                ui.checkbox(&mut config.issues, "Issues novas");
                ui.checkbox(&mut config.ci, "Falhas de CI");
            });
            ui.horizontal(|ui| {
                faint(ui, "Verificar a cada");
                ui.add(egui::Slider::new(&mut config.minutes, 1..=60).suffix(" min"));
            });
        });
        ui.add_space(8.0);
        faint(
            ui,
            "Projetos observados (use \"Observar\" no projeto, no módulo GitHub):",
        );
        if config.repos.is_empty() {
            faint(ui, "nenhum ainda");
        }
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            for (i, repo) in config.repos.iter().enumerate() {
                if ui
                    .button(format!("{repo} ×"))
                    .on_hover_text("Parar de observar")
                    .clicked()
                {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                config.repos.remove(i);
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Testar notificação").clicked() {
                notify("DevStation", "As notificações estão funcionando.");
            }
            if !status.is_empty() {
                faint(ui, &status);
            }
        });
        if config != watch {
            self.set_watch_config(config);
        }
    }

    fn add_org(&mut self, name: String) {
        // Nomes do GitHub: letras, números e hífen; barra o resto antes de ir ao gh.
        let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if valid && !self.orgs.iter().any(|o| o.eq_ignore_ascii_case(&name)) {
            self.orgs.push(name);
        }
    }
}

fn prs_section(ui: &mut Ui, prs: &Result<Vec<Pr>, String>) {
    match prs {
        Err(err) => {
            section_title(ui, "Pull requests");
            error(ui, err);
        }
        Ok(prs) => {
            section_title(ui, &format!("Pull requests abertos · {}", prs.len()));
            if prs.is_empty() {
                faint(ui, "nenhum PR aberto");
            }
            for pr in prs {
                let ci = rollup(&pr.status_check_rollup);
                let status = if ci == Some(Ci::Failed) {
                    (Ci::Failed.label(), Ci::Failed.color())
                } else if pr.is_draft {
                    ("rascunho", theme::faint())
                } else {
                    match pr.review_decision.as_deref() {
                        Some("APPROVED") => ("aprovado", theme::accent()),
                        Some("CHANGES_REQUESTED") => ("alterações pedidas", theme::danger()),
                        Some("REVIEW_REQUIRED") => ("aguardando review", theme::dim()),
                        _ => ("aberto", theme::dim()),
                    }
                };
                let mut meta = format!(
                    "{} · {} · {}",
                    pr.author.login,
                    pr.head_ref_name,
                    day(&pr.updated_at)
                );
                if let Some(ci) = ci.filter(|ci| *ci != Ci::Failed) {
                    meta.push_str(" · ");
                    meta.push_str(ci.label());
                }
                item(
                    ui,
                    &format!("#{}", pr.number),
                    &pr.title,
                    &meta,
                    Some(status),
                    &pr.url,
                );
            }
        }
    }
}

fn issues_section(ui: &mut Ui, issues: &Result<Vec<Issue>, String>) {
    match issues {
        Err(err) => {
            section_title(ui, "Issues");
            error(ui, err);
        }
        Ok(issues) => {
            section_title(ui, &format!("Issues abertas · {}", issues.len()));
            if issues.is_empty() {
                faint(ui, "nenhuma issue aberta");
            }
            for issue in issues {
                let mut meta = format!("{} · {}", issue.author.login, day(&issue.updated_at));
                for label in &issue.labels {
                    meta.push_str(" · ");
                    meta.push_str(&label.name);
                }
                item(
                    ui,
                    &format!("#{}", issue.number),
                    &issue.title,
                    &meta,
                    None,
                    &issue.url,
                );
            }
        }
    }
}

/// Linha clicável de PR/issue; o clique abre a página no navegador.
fn runs_section(ui: &mut Ui, runs: &Result<Vec<Run>, String>) {
    section_title(ui, "CI · execuções recentes");
    match runs {
        Err(err) => error(ui, err),
        Ok(runs) if runs.is_empty() => faint(ui, "nenhuma execução de GitHub Actions"),
        Ok(runs) => {
            for run in runs {
                let ci = run.ci();
                let meta = format!(
                    "{} · {} · {}",
                    run.workflow_name,
                    run.head_branch,
                    day(&run.created_at)
                );
                item(
                    ui,
                    "",
                    &run.display_title,
                    &meta,
                    Some((ci.label(), ci.color())),
                    &run.url,
                );
            }
        }
    }
}

fn item(
    ui: &mut Ui,
    tag: &str,
    title: &str,
    meta: &str,
    status: Option<(&str, egui::Color32)>,
    url: &str,
) {
    let response = Frame::new()
        .fill(theme::raised())
        .stroke(egui::Stroke::new(1.0, theme::hairline()))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 8))
        .shadow(theme::shadow_card())
        .show(ui, |ui| {
            // Texto selecionável engoliria o clique que abre o PR/issue.
            ui.style_mut().interaction.selectable_labels = false;
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tag)
                        .font(theme::mono(11.5))
                        .color(theme::faint()),
                );
                ui.add(
                    Label::new(
                        RichText::new(title)
                            .font(theme::ui(13.0))
                            .color(theme::text()),
                    )
                    .truncate(),
                );
                if let Some((text, color)) = status {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        pill(ui, text, color, theme::hover());
                    });
                }
            });
            ui.add(
                Label::new(
                    RichText::new(meta)
                        .font(theme::mono(10.5))
                        .color(theme::faint()),
                )
                .truncate(),
            );
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Abrir no navegador");
    if response.clicked() {
        open(url);
    }
    ui.add_space(6.0);
}

fn repo_row(
    ui: &mut Ui,
    repo: &GhRepo,
    selected: bool,
    watched: bool,
    favorite: bool,
) -> (Response, bool) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected {
        ui.painter().rect_filled(rect, 8.0, theme::hover());
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, theme::hover().gamma_multiply(0.55));
    }
    let dot = if watched {
        theme::accent()
    } else {
        theme::faint()
    };
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 3.5, dot);
    let right = if repo.is_private {
        format!("privado · {}", day(&repo.updated_at))
    } else {
        day(&repo.updated_at).to_string()
    };
    let right = ui
        .painter()
        .layout_no_wrap(right, theme::mono(10.5), theme::dim());
    // O texto para antes da coluna da direita (data e estrela).
    let room = rect.width() - 28.0 - right.size().x - 34.0 - 10.0;
    let budget = (room / 7.0).max(8.0) as usize;
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.top() + 9.0),
        egui::Align2::LEFT_TOP,
        crate::format::elide(&repo.name_with_owner, budget),
        theme::ui(13.0),
        theme::text(),
    );
    let sub = repo.description.as_deref().unwrap_or("sem descrição");
    let budget = (room / 6.4).max(8.0) as usize;
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.bottom() - 20.0),
        egui::Align2::LEFT_TOP,
        crate::format::elide(sub, budget),
        theme::mono(10.5),
        theme::faint(),
    );
    ui.painter().galley(
        egui::pos2(
            rect.right() - 34.0 - right.size().x,
            rect.center().y - right.size().y / 2.0,
        ),
        right,
        theme::dim(),
    );
    let star_clicked = super::ui::star(ui, rect, response.id.with("star"), favorite);
    (response, star_clicked)
}

fn faint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::ui(12.0))
            .color(theme::faint()),
    );
}

fn error(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::mono(11.5))
            .color(theme::danger()),
    );
}

/// "2026-12-07T10:00:00Z" → "2026-12-07".
fn day(iso: &str) -> &str {
    iso.get(..10).unwrap_or(iso)
}

pub(super) fn open(url: &str) {
    proc::open_url(url);
}

fn gh_json<T: serde::de::DeserializeOwned>(args: &[&str]) -> Result<T, String> {
    let text = proc::run("gh", args).map_err(|err| {
        format!("{err:#}\n(o GitHub CLI `gh` precisa estar instalado e logado: gh auth login)")
    })?;
    serde_json::from_str(&text).map_err(|err| format!("resposta inesperada do gh: {err}"))
}

#[derive(Deserialize)]
struct Item {
    number: u64,
    title: String,
    #[serde(default)]
    author: Author,
}

/// Verifica os projetos observados em segundo plano. A primeira leitura de cada
/// projeto/tipo só memoriza o que já existe; avisa apenas o que surgir depois.
fn spawn_watcher(config: Arc<Mutex<WatchConfig>>, status: Arc<Mutex<String>>) {
    std::thread::spawn(move || {
        let mut seen: HashMap<(String, &'static str), HashSet<u64>> = HashMap::new();
        let mut last: Option<Instant> = None;
        loop {
            let cfg = config.lock().map(|c| c.clone()).unwrap_or_default();
            let due = last.is_none_or(|t| {
                t.elapsed() >= Duration::from_secs(u64::from(cfg.minutes.max(1)) * 60)
            });
            if cfg.enabled && due {
                last = Some(Instant::now());
                let mut errors = 0;
                for repo in &cfg.repos {
                    for (kind, on) in [("pr", cfg.prs), ("issue", cfg.issues)] {
                        if !on {
                            continue;
                        }
                        let Ok(items) = gh_json::<Vec<Item>>(&[
                            kind,
                            "list",
                            "-R",
                            repo,
                            "--limit",
                            "50",
                            "--json",
                            "number,title,author",
                        ]) else {
                            errors += 1;
                            continue;
                        };
                        let key = (repo.clone(), kind);
                        let ids: Vec<u64> = items.iter().map(|i| i.number).collect();
                        let new = newer(seen.get(&key), &ids);
                        for item in items.iter().filter(|i| new.contains(&i.number)) {
                            let what = if kind == "pr" {
                                "Novo PR"
                            } else {
                                "Nova issue"
                            };
                            notify(
                                &format!("{what} em {repo}"),
                                &format!("#{} {} — {}", item.number, item.title, item.author.login),
                            );
                        }
                        seen.entry(key).or_default().extend(ids);
                    }
                    if cfg.ci {
                        let Ok(runs) = gh_json::<Vec<Run>>(&[
                            "run", "list", "-R", repo, "--limit", "20", "--json", RUN_FIELDS,
                        ]) else {
                            errors += 1;
                            continue;
                        };
                        // Guarda só as falhas: uma execução vista rodando e que falha
                        // depois ainda gera aviso.
                        let failed: Vec<&Run> =
                            runs.iter().filter(|r| r.ci() == Ci::Failed).collect();
                        let ids: Vec<u64> = failed.iter().map(|r| r.database_id).collect();
                        let key = (repo.clone(), "ci");
                        let new = fresh(seen.get(&key), &ids);
                        for run in failed.iter().filter(|r| new.contains(&r.database_id)) {
                            notify(
                                &format!("CI falhou em {repo}"),
                                &format!(
                                    "{} · {} — {}",
                                    run.workflow_name, run.head_branch, run.display_title
                                ),
                            );
                        }
                        seen.insert(key, ids.into_iter().collect());
                    }
                }
                let now = jiff::ZonedDateTime::now().strftime("%H:%M");
                let text = if errors > 0 {
                    format!("última verificação {now} · {errors} falha(s) no gh")
                } else {
                    format!("última verificação {now}")
                };
                if let Ok(mut guard) = status.lock() {
                    *guard = text;
                }
            }
            if !cfg.enabled {
                // Religar depois verifica na hora.
                last = None;
            }
            std::thread::sleep(Duration::from_secs(15));
        }
    });
}

/// PRs e issues criados depois de tudo o que já foi visto. Fechar um item traz
/// um mais antigo para dentro do limite da consulta, e esse não é novidade.
fn newer(old: Option<&HashSet<u64>>, ids: &[u64]) -> Vec<u64> {
    let top = old.and_then(|old| old.iter().max()).copied().unwrap_or(0);
    let mut new = fresh(old, ids);
    new.retain(|id| *id > top);
    new
}

/// Itens que não estavam na leitura anterior; sem leitura anterior, nenhum.
fn fresh(old: Option<&HashSet<u64>>, ids: &[u64]) -> Vec<u64> {
    match old {
        Some(old) => ids.iter().copied().filter(|id| !old.contains(id)).collect(),
        None => Vec::new(),
    }
}

fn notify(title: &str, body: &str) {
    proc::notify(title, body.to_string());
}

#[cfg(test)]
mod tests {
    #[test]
    fn favorites_go_first_and_toggle() {
        let items = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let mut favs = vec![];
        super::super::ui::toggle_favorite(&mut favs, "c".to_string());
        let order: Vec<&String> = super::super::ui::favorites_first(&items, &favs, |s| s.clone());
        assert_eq!(order, vec!["c", "a", "b"]);
        super::super::ui::toggle_favorite(&mut favs, "c".to_string());
        assert!(favs.is_empty());
    }

    #[test]
    fn fresh_seeds_first_then_reports_new() {
        assert!(fresh(None, &[1, 2]).is_empty());
        let old: HashSet<u64> = [1].into();
        assert_eq!(fresh(Some(&old), &[1, 2]), vec![2]);

        let old: HashSet<u64> = [60, 59].into();
        assert_eq!(newer(Some(&old), &[61, 60, 10]), vec![61]);
        assert_eq!(newer(Some(&HashSet::new()), &[1]), vec![1]);
        assert!(newer(None, &[1]).is_empty());
    }

    #[test]
    fn cache_round_trips_and_covers_failures() {
        let json = r#"[{"number":3,"title":"feat","url":"u","statusCheckRollup":[{"status":"COMPLETED","conclusion":"SUCCESS"}]}]"#;
        let prs: Vec<Pr> = serde_json::from_str(json).unwrap();
        let cache = CachedDetail {
            prs,
            ..CachedDetail::default()
        };
        let back: CachedDetail =
            serde_json::from_str(&serde_json::to_string(&cache).unwrap()).unwrap();
        assert_eq!(rollup(&back.prs[0].status_check_rollup), Some(Ci::Ok));

        assert_eq!(or_cached(Err("x".into()), Some(&1)), Ok(1));
        assert_eq!(or_cached(Ok(2), Some(&1)), Ok(2));
        assert_eq!(or_cached::<i32>(Err("x".into()), None), Err("x".into()));
    }

    #[test]
    fn rolls_up_ci_checks() {
        let check = |status: Option<&str>, conclusion: Option<&str>| Check {
            status: status.map(Into::into),
            conclusion: conclusion.map(Into::into),
            state: None,
        };
        assert_eq!(rollup(&[]), None);
        let ok = check(Some("COMPLETED"), Some("SUCCESS"));
        assert_eq!(rollup(std::slice::from_ref(&ok)), Some(Ci::Ok));
        assert_eq!(
            rollup(&[ok.clone(), check(Some("IN_PROGRESS"), None)]),
            Some(Ci::Running)
        );
        assert_eq!(
            rollup(&[ok, check(Some("COMPLETED"), Some("FAILURE"))]),
            Some(Ci::Failed)
        );
        let json = r#"[{"databaseId":7,"status":"completed","conclusion":"failure"}]"#;
        let runs: Vec<Run> = serde_json::from_str(json).unwrap();
        assert_eq!(runs[0].ci(), Ci::Failed);
    }

    use super::*;

    #[test]
    fn parses_gh_pr_json() {
        let json = r#"[{"number":3,"title":"feat","author":{"login":"a"},"isDraft":false,
            "headRefName":"x","reviewDecision":"","updatedAt":"2026-12-07T10:00:00Z","url":"u"}]"#;
        let prs: Vec<Pr> = serde_json::from_str(json).unwrap();
        assert_eq!(prs[0].number, 3);
        assert_eq!(day(&prs[0].updated_at), "2026-12-07");
    }

    #[test]
    fn add_org_rejects_invalid_and_duplicates() {
        let mut gh = GitHub::new(egui::Context::default());
        gh.add_org("rust-lang".into());
        gh.add_org("Rust-Lang".into());
        gh.add_org("../etc".into());
        gh.add_org(String::new());
        assert_eq!(gh.orgs, vec!["rust-lang".to_string()]);
    }

    #[test]
    fn parses_issue_without_author() {
        let json = r#"[{"number":1,"title":"bug","labels":[{"name":"bug"}],"url":"u"}]"#;
        let issues: Vec<Issue> = serde_json::from_str(json).unwrap();
        assert_eq!(issues[0].labels[0].name, "bug");
        assert_eq!(day(""), "");
    }
}
