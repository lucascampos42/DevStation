//! Estado do app e a lógica que não desenha nada.

use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::Ui;

use crate::modules::history::filters::*;
use crate::modules::history::model::{self, Message, Role, Session, Source};
use crate::modules::history::settings;
use crate::modules::history::sources::{self, TrashEntry};
use crate::theme;

pub(crate) struct Detail {
    pub(crate) key: String,
    pub(crate) messages: Vec<Message>,
}

#[derive(Clone)]
pub(crate) enum Confirm {
    One(String),
    Many(Vec<String>),
}

pub(crate) enum RowAction {
    None,
    Open,
    Trash,
}

/// Aba do cabeçalho.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    History,
    Essentials,
}

pub(crate) struct App {
    pub(crate) view: View,
    /// Texto digitado no menu de projetos.
    pub(crate) project_query: String,
    /// Índice em `essentials::CATALOG` do item aberto.
    pub(crate) essential: usize,
    pub(crate) essential_agent: crate::modules::history::essentials::Agent,
    pub(crate) essential_kind: Option<crate::modules::history::essentials::Kind>,
    pub(crate) sessions: Vec<Session>,
    pub(crate) warnings: Vec<String>,
    pub(crate) filter: String,
    pub(crate) project_filter: Option<String>,
    pub(crate) period: Period,
    pub(crate) enabled: Vec<Source>,
    pub(crate) selected: Option<String>,
    pub(crate) detail: Option<Detail>,
    /// Conversa cuja transcrição está sendo lida fora da thread da UI.
    pub(crate) detail_pending: Option<(String, Arc<Mutex<Option<Detail>>>)>,
    /// Índices de `sessions` que passam nos filtros, recalculados só quando
    /// algum filtro ou o índice de busca muda.
    pub(crate) visible: Vec<usize>,
    visible_fp: Option<u64>,
    /// Metadados já normalizados para a busca, paralelos a `sessions`.
    search_keys: Vec<String>,
    /// Títulos normalizados, para ordenar por nome sem realocar a cada quadro.
    name_keys: Vec<String>,
    pub(crate) projects_cache: Vec<(String, String)>,
    source_counts: HashMap<Source, usize>,
    project_sizes: HashMap<String, usize>,
    pub(crate) hovered: Option<String>,
    pub(crate) selecting: bool,
    pub(crate) checked: BTreeSet<String>,
    pub(crate) status: String,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) trash: bool,
    pub(crate) trash_entries: Vec<TrashEntry>,
    pub(crate) trash_selected: Option<std::path::PathBuf>,
    /// Transcrição da entrada aberta na lixeira, lida só quando ela é aberta.
    pub(crate) trash_messages: Option<(std::path::PathBuf, Vec<Message>)>,
    pub(crate) purge: Option<std::path::PathBuf>,
    pub(crate) empty_trash: bool,
    pub(crate) help: bool,
    pub(crate) focused: bool,
    pub(crate) scroll_match: bool,
    pub(crate) scroll_list: bool,
    pub(crate) theme: egui::ThemePreference,
    pub(crate) ctx: egui::Context,
    /// Texto das conversas em minúsculas, para buscar no conteúdo.
    pub(crate) index: Arc<Mutex<HashMap<String, String>>>,
    /// Mensagens por conversa (sem chamadas de ferramenta), lidas com o índice.
    pub(crate) counts: Arc<Mutex<HashMap<String, usize>>>,
    pub(crate) sort: SortBy,
    /// Reloads incrementam isto; um índice antigo não sobrescreve o novo.
    pub(crate) index_epoch: Arc<AtomicU64>,
    /// Sobe a cada conversa publicada no índice, para refazer a lista.
    pub(crate) index_version: Arc<AtomicU64>,
    /// O índice passou do teto global e parte do texto ficou de fora.
    pub(crate) index_capped: Arc<AtomicBool>,
    /// `updated` de cada conversa no índice: a que não mudou não é relida.
    pub(crate) indexed_at: Arc<Mutex<HashMap<String, i64>>>,
    /// Impressão digital da lista já indexada, para não reler tudo ao atualizar.
    pub(crate) indexed: Option<u64>,
    pub(crate) saved: settings::Settings,
    pub(crate) last_save: Instant,
    /// Largura atual do painel da lista, lida a cada quadro.
    pub(crate) list_width: f32,
    /// Versão nova encontrada no GitHub, preenchida em segundo plano.
    pub(crate) update: Arc<Mutex<Option<crate::modules::history::update::Release>>>,
}

impl App {
    pub(crate) fn new(ctx: &egui::Context, settings: settings::Settings) -> Self {
        let ctx = ctx.clone();
        let enabled = match &settings.sources {
            None => Source::ALL.to_vec(),
            Some(keys) => Source::ALL
                .iter()
                .copied()
                .filter(|source| keys.iter().any(|key| key == source.key()))
                .collect(),
        };
        let mut app = Self {
            view: View::History,
            project_query: String::new(),
            essential: 0,
            essential_agent: crate::modules::history::essentials::Agent::Claude,
            essential_kind: None,
            sessions: Vec::new(),
            warnings: Vec::new(),
            filter: String::new(),
            project_filter: settings.project.clone(),
            period: Period::from_key(&settings.period),
            enabled,
            selected: None,
            detail: None,
            detail_pending: None,
            visible: Vec::new(),
            visible_fp: None,
            search_keys: Vec::new(),
            name_keys: Vec::new(),
            projects_cache: Vec::new(),
            source_counts: HashMap::new(),
            project_sizes: HashMap::new(),
            hovered: None,
            selecting: false,
            checked: BTreeSet::new(),
            status: String::new(),
            confirm: None,
            trash: false,
            trash_entries: Vec::new(),
            trash_selected: None,
            trash_messages: None,
            purge: None,
            empty_trash: false,
            help: false,
            focused: true,
            scroll_match: false,
            scroll_list: false,
            theme: theme_preference(&settings.theme),
            ctx: ctx.clone(),
            index: Arc::new(Mutex::new(HashMap::new())),
            counts: Arc::new(Mutex::new(HashMap::new())),
            sort: SortBy::from_key(&settings.sort),
            list_width: settings.list_width.unwrap_or(440.0).max(400.0),
            index_epoch: Arc::new(AtomicU64::new(0)),
            index_version: Arc::new(AtomicU64::new(0)),
            index_capped: Arc::new(AtomicBool::new(false)),
            indexed_at: Arc::default(),
            indexed: None,
            update: if settings.check_updates {
                crate::modules::history::update::spawn(ctx)
            } else {
                Arc::new(Mutex::new(None))
            },
            saved: settings,
            last_save: Instant::now(),
        };
        app.reload();
        app
    }

    pub(crate) fn reload(&mut self) {
        let listing = sources::list_all();
        self.sessions = listing.sessions;
        self.warnings = listing.warnings;

        if let Some(key) = &self.selected
            && !self.sessions.iter().any(|s| &s.key() == key)
        {
            self.selected = None;
            self.detail = None;
            self.detail_pending = None;
        }

        if let Some(project) = &self.project_filter
            && !self.sessions.iter().any(|s| &s.project == project)
        {
            self.project_filter = None;
        }

        let sessions = &self.sessions;
        self.checked
            .retain(|key| sessions.iter().any(|s| &s.key() == key));

        self.source_counts.clear();
        self.project_sizes.clear();
        for session in &self.sessions {
            *self.source_counts.entry(session.source).or_default() += 1;
            if !session.project.trim().is_empty() {
                *self
                    .project_sizes
                    .entry(session.project.clone())
                    .or_default() += 1;
            }
        }

        // Índices paralelos a `sessions`, usados pela lista a cada quadro.
        self.search_keys = self
            .sessions
            .iter()
            .map(|s| {
                crate::modules::history::search::fold(&format!(
                    "{}\n{}\n{}",
                    s.title, s.project, s.id
                ))
            })
            .collect();
        self.name_keys = self
            .sessions
            .iter()
            .map(|s| crate::modules::history::search::fold(s.title_or_id()))
            .collect();
        self.projects_cache = self.projects();
        // Já refaz `visible`: são posições em `sessions`, e a lista pode ter encolhido
        // no meio do quadro.
        self.visible_fp = None;
        self.refresh_visible();

        self.start_index();
    }

    /// Lê a transcrição de todas as conversas fora da thread da UI; a busca
    /// passa a achar pelo texto assim que o índice fica pronto.
    pub(crate) fn start_index(&mut self) {
        // Atualizar sem nada novo (voltar o foco para a janela, por exemplo)
        // não deve reler todas as transcrições.
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for session in &self.sessions {
            std::hash::Hash::hash(&session.key(), &mut hasher);
            std::hash::Hash::hash(&session.updated, &mut hasher);
        }
        let fingerprint = std::hash::Hasher::finish(&hasher);
        if self.indexed == Some(fingerprint) {
            return;
        }
        self.indexed = Some(fingerprint);

        let epoch = self.index_epoch.fetch_add(1, Ordering::Relaxed) + 1;
        let index = self.index.clone();
        let epochs = self.index_epoch.clone();
        let counts = self.counts.clone();
        let versions = self.index_version.clone();
        let capped = self.index_capped.clone();
        let indexed_at = self.indexed_at.clone();
        let sessions = self.sessions.clone();
        let ctx = self.ctx.clone();

        // Só sai do índice o que não existe mais; o resto continua buscável
        // enquanto a releitura substitui conversa a conversa.
        if let Ok(mut guard) = index.lock() {
            let alive: std::collections::HashSet<String> =
                self.sessions.iter().map(Session::key).collect();
            guard.retain(|key, _| alive.contains(key));
        }
        self.index_capped.store(false, Ordering::Relaxed);
        self.index_version.fetch_add(1, Ordering::Relaxed);

        std::thread::spawn(move || {
            // Teto global (não só por conversa): evita centenas de MB em RAM.
            const BUDGET: usize = 64 << 20;
            let mut used = 0usize;
            for session in sessions {
                let key = session.key();
                let unchanged = session.updated > 0
                    && indexed_at
                        .lock()
                        .is_ok_and(|seen| seen.get(&key) == Some(&session.updated));
                if unchanged
                    && let Some(len) = index
                        .lock()
                        .ok()
                        .and_then(|map| map.get(&key).map(String::len))
                    && used + len <= BUDGET
                {
                    used += len;
                    continue;
                }
                let messages = sources::detail(&session).unwrap_or_default();
                let count = messages.iter().filter(|m| m.role != Role::Tool).count();
                let mut text = model::transcript(&messages);
                // shortcut: sessão gigante fica indexada só no começo; aumentar se doer.
                if text.len() > 1 << 20 {
                    text.truncate(text.floor_char_boundary(1 << 20));
                }
                text.push_str(&session.preview);
                if epochs.load(Ordering::Relaxed) != epoch {
                    return;
                }
                let folded = crate::modules::history::search::fold(&text);
                // Publica cada conversa assim que lê, para a busca funcionar
                // mesmo quando uma fonte lenta ainda está sendo lida.
                if used.saturating_add(folded.len()) <= BUDGET {
                    used += folded.len();
                    if let Ok(mut guard) = index.lock() {
                        guard.insert(session.key(), folded);
                    }
                    if let Ok(mut seen) = indexed_at.lock() {
                        seen.insert(key, session.updated);
                    }
                } else {
                    // Fora do teto: tira a versão antiga para o total não passar dele.
                    if let Ok(mut guard) = index.lock() {
                        guard.remove(&session.key());
                    }
                    capped.store(true, Ordering::Relaxed);
                }
                if let Ok(mut guard) = counts.lock() {
                    guard.insert(session.key(), count);
                }
                versions.fetch_add(1, Ordering::Relaxed);
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn snapshot(&self) -> settings::Settings {
        settings::Settings {
            theme: match self.theme {
                egui::ThemePreference::Light => "light",
                egui::ThemePreference::Dark => "dark",
                egui::ThemePreference::System => "system",
            }
            .to_string(),
            sources: Some(
                self.enabled
                    .iter()
                    .map(|source| source.key().to_string())
                    .collect(),
            ),
            project: self.project_filter.clone(),
            period: self.period.key().to_string(),
            // O arquivo é o mesmo do chathist avulso: a janela daqui não é a dele.
            window: self.saved.window,
            sort: self.sort.key().to_string(),
            list_width: Some(self.list_width.round()),
            check_updates: self.saved.check_updates,
        }
    }

    /// Grava as preferências um instante depois da última mudança, para não
    /// escrever um arquivo a cada tecla.
    pub(crate) fn persist_settings(&mut self) {
        let due = self.last_save + Duration::from_millis(800);
        if let Some(remaining) = due.checked_duration_since(Instant::now()) {
            // Acorda a UI no vencimento; sem isso o app pode ficar parado e nunca salvar.
            self.ctx.request_repaint_after(remaining);
            return;
        }
        self.last_save = Instant::now();
        let current = self.snapshot();
        if current != self.saved && current.save().is_ok() {
            self.saved = current;
        }
    }

    pub(crate) fn restore_entry(&mut self, entry: &sources::TrashEntry) {
        match sources::restore(entry) {
            Ok(()) => {
                self.status = format!(
                    "“{}” restaurada no {}",
                    entry.title_or_id(),
                    entry.source.label()
                );
                self.trash_selected = None;
                self.trash_messages = None;
                self.load_trash();
                self.reload();
            }
            Err(err) => self.status = format!("Não foi possível restaurar: {err:#}"),
        }
    }

    pub(crate) fn load_trash(&mut self) {
        self.trash_entries = sources::trash_entries();
        if let Some(path) = &self.trash_selected
            && !self.trash_entries.iter().any(|entry| &entry.path == path)
        {
            self.trash_selected = None;
            self.trash_messages = None;
        }
    }

    /// Lê a conversa selecionada numa thread. O painel mostra "Carregando…"
    /// enquanto isso; o quadro não fica preso lendo SQLite ou JSON gigante.
    pub(crate) fn ensure_detail(&mut self) {
        let Some(key) = self.selected.clone() else {
            self.detail = None;
            self.detail_pending = None;
            return;
        };
        if self.detail.as_ref().is_some_and(|d| d.key == key) {
            return;
        }
        if let Some((pending, slot)) = &self.detail_pending
            && *pending == key
        {
            let loaded = slot.lock().ok().and_then(|mut slot| slot.take());
            if let Some(detail) = loaded {
                if detail.key == key {
                    self.detail = Some(detail);
                }
                self.detail_pending = None;
            }
            return;
        }
        let Some(session) = self.sessions.iter().find(|s| s.key() == key).cloned() else {
            return;
        };
        let slot = Arc::new(Mutex::new(None));
        self.detail_pending = Some((key.clone(), slot.clone()));
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let messages = sources::detail(&session).unwrap_or_else(|err| {
                vec![Message {
                    role: Role::System,
                    text: format!("Erro ao carregar: {err:#}"),
                }]
            });
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(Detail { key, messages });
            }
            ctx.request_repaint();
        });
    }

    /// Recalcula a lista só quando um filtro ou o índice mudou. Roda uma vez
    /// por quadro, no máximo, e o resto do quadro reusa `visible`.
    pub(crate) fn refresh_visible(&mut self) {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.filter.hash(&mut hasher);
        self.enabled.hash(&mut hasher);
        self.project_filter.hash(&mut hasher);
        self.period.key().hash(&mut hasher);
        // Períodos são relativos a hoje: a lista vence à meia-noite.
        chrono::Local::now().date_naive().hash(&mut hasher);
        self.sort.key().hash(&mut hasher);
        // O texto indexado só muda a lista quando há busca (ou ordenação por
        // tamanho); na indexação inicial não vale refazer a lista a cada conversa.
        if !self.filter.trim().is_empty() || self.sort == SortBy::Longest {
            self.index_version.load(Ordering::Relaxed).hash(&mut hasher);
        }
        let fingerprint = Hasher::finish(&hasher);
        if self.visible_fp != Some(fingerprint) {
            self.visible = self.filtered();
            self.visible_fp = Some(fingerprint);
        }
    }

    pub(crate) fn select(&mut self, session: &Session) {
        self.selected = Some(session.key());
        self.detail = None;
        self.detail_pending = None;
        self.status.clear();
        self.scroll_match = !self.filter.trim().is_empty();
    }

    pub(crate) fn filtered(&self) -> Vec<usize> {
        let needle = crate::modules::history::search::fold(self.filter.trim());
        let now = chrono::Local::now();
        let index = self.index.lock().ok();
        let mut list = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| self.enabled.contains(&s.source))
            .filter(|(_, s)| {
                self.project_filter
                    .as_ref()
                    .is_none_or(|project| &s.project == project)
            })
            .filter(|(_, s)| self.period.contains(s.updated, now))
            .filter(|(i, s)| {
                needle.is_empty()
                    || self
                        .search_keys
                        .get(*i)
                        .is_some_and(|meta| meta.contains(&needle))
                    || index
                        .as_ref()
                        .is_some_and(|map| map.get(&s.key()).is_some_and(|t| t.contains(&needle)))
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        self.sort_indices(&mut list);
        list
    }

    pub(crate) fn sort_indices(&self, list: &mut [usize]) {
        let counts = self.counts.lock().ok();
        let count = |i: usize| {
            counts
                .as_ref()
                .and_then(|c| c.get(&self.sessions[i].key()).copied())
                .unwrap_or(0)
        };
        match self.sort {
            SortBy::Recent => {}
            SortBy::Oldest => list.reverse(),
            SortBy::Name => {
                list.sort_by(|&a, &b| {
                    self.name_keys
                        .get(a)
                        .map(String::as_str)
                        .unwrap_or_default()
                        .cmp(
                            self.name_keys
                                .get(b)
                                .map(String::as_str)
                                .unwrap_or_default(),
                        )
                });
            }
            SortBy::Longest => list.sort_by_key(|&i| std::cmp::Reverse(count(i))),
        }
    }

    pub(crate) fn index_is_capped(&self) -> bool {
        self.index_capped.load(Ordering::Relaxed) && !self.filter.trim().is_empty()
    }

    pub(crate) fn message_count(&self, session: &Session) -> Option<usize> {
        self.counts.lock().ok()?.get(&session.key()).copied()
    }

    /// ↑/↓ percorrem a lista e abrem a conversa; com a busca em foco, ↓ entra
    /// na lista. No modo de seleção, Enter marca ou desmarca a conversa atual.
    /// Algum diálogo aberto: atalhos globais ficam desligados.
    pub(crate) fn modal_open(&self) -> bool {
        self.help || self.confirm.is_some() || self.purge.is_some() || self.empty_trash
    }

    pub(crate) fn keyboard_nav(&mut self, ctx: &egui::Context) {
        if self.view != View::History
            || self.trash
            || self.help
            || self.confirm.is_some()
            || self.purge.is_some()
            || self.empty_trash
        {
            return;
        }
        let search_focused = ctx.memory(|m| m.has_focus(egui::Id::unique("search")));
        if ctx.text_edit_focused() && !search_focused {
            return;
        }
        let (up, down, enter) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Enter),
            )
        });
        if search_focused && !down {
            return;
        }

        if enter && self.selecting && !search_focused {
            if let Some(key) = self.selected.clone() {
                self.toggle_checked(key);
            }
            return;
        }
        if !up && !down {
            return;
        }

        let list = self.visible.clone();
        if list.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|key| list.iter().position(|&i| &self.sessions[i].key() == key));
        let next = match (current, down) {
            (None, _) => 0,
            (Some(i), true) => (i + 1).min(list.len() - 1),
            (Some(i), false) => i.saturating_sub(1),
        };
        if search_focused {
            ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique("search")));
        }
        if current != Some(next) {
            let session = self.sessions[list[next]].clone();
            self.select(&session);
            self.scroll_list = true;
        }
    }

    pub(crate) fn source_count(&self, source: Source) -> usize {
        self.source_counts.get(&source).copied().unwrap_or(0)
    }

    pub(crate) fn project_size(&self, project: &str) -> usize {
        self.project_sizes.get(project).copied().unwrap_or(0)
    }

    pub(crate) fn has_filters(&self) -> bool {
        !self.filter.trim().is_empty()
            || self.project_filter.is_some()
            || self.period != Period::Any
            || Source::ALL
                .iter()
                .any(|s| !self.enabled.contains(s) && self.source_count(*s) > 0)
    }

    pub(crate) fn clear_filters(&mut self) {
        self.filter.clear();
        self.project_filter = None;
        self.period = Period::Any;
        self.enabled = Source::ALL.to_vec();
    }

    pub(crate) fn projects(&self) -> Vec<(String, String)> {
        let mut projects: Vec<(String, String)> = self
            .sessions
            .iter()
            .filter(|s| !s.project.trim().is_empty())
            .map(|s| (s.project.clone(), s.project_name()))
            .collect();
        projects.sort_by(|a, b| (a.1.to_lowercase(), &a.0).cmp(&(b.1.to_lowercase(), &b.0)));
        projects.dedup_by(|a, b| a.0 == b.0);
        disambiguate_projects(&mut projects);
        projects
    }

    pub(crate) fn toggle_checked(&mut self, key: String) {
        if !self.checked.remove(&key) {
            self.checked.insert(key);
        }
    }

    pub(crate) fn check_all_visible(&mut self) {
        for index in self.visible.clone() {
            self.checked.insert(self.sessions[index].key());
        }
    }

    pub(crate) fn exit_selecting(&mut self) {
        self.selecting = false;
        self.checked.clear();
    }

    pub(crate) fn trash_one(&mut self, key: &str) {
        let Some(session) = self.sessions.iter().find(|s| s.key() == key).cloned() else {
            return;
        };
        self.status = match sources::trash(&session) {
            Ok(path) => format!("Movido para {}", path.display()),
            Err(err) => format!("Falha ao remover: {err:#}"),
        };
        self.selected = None;
        self.detail = None;
        self.detail_pending = None;
        self.reload();
    }

    pub(crate) fn trash_many(&mut self, keys: Vec<String>) {
        // shortcut: one open/transaction per session; batch if bulk deletes get slow.
        let mut moved = 0usize;
        let mut failures = 0usize;
        let mut first_error: Option<String> = None;
        for key in keys {
            let Some(session) = self.sessions.iter().find(|s| s.key() == key).cloned() else {
                continue;
            };
            match sources::trash(&session) {
                Ok(_) => moved += 1,
                Err(err) => {
                    failures += 1;
                    first_error
                        .get_or_insert_with(|| format!("{}: {err:#}", session.title_or_id()));
                }
            }
        }

        self.status = match first_error {
            None => format!("{moved} conversa(s) movida(s) para a lixeira"),
            Some(error) => format!("{moved} movida(s), {failures} falha(s). Primeira: {error}"),
        };
        self.selected = None;
        self.detail = None;
        self.detail_pending = None;
        self.exit_selecting();
        self.reload();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.refresh_visible();
        self.ensure_detail();
        self.persist_settings();
        let ctx = ui.ctx().clone();

        // Relê as conversas ao voltar para a janela: o que mudou nos outros apps
        // aparece sozinho, sem precisar do botão.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused && !self.focused {
            self.reload();
        }
        self.focused = focused;
        self.keyboard_nav(&ctx);
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::F5)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::R)
        }) {
            self.reload();
        }

        // Follow live OS theme changes while in "Sistema".
        if self.theme == egui::ThemePreference::System
            && let Some(system) = ctx.system_theme()
        {
            let light = system == egui::Theme::Light;
            if light != theme::is_light() {
                theme::apply_palette(&ctx, light);
            }
        }

        let other_modal = self.confirm.is_some() || self.purge.is_some() || self.empty_trash;
        if !other_modal && ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.help = !self.help;
        }
        if self.help {
            self.show_help(&ctx);
        }

        // Esc na busca só limpa a busca; não sai do modo nem da lixeira.
        let escape = !self.modal_open()
            && !ctx.text_edit_focused()
            && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape && self.selecting {
            self.exit_selecting();
        }

        if escape && !self.selecting && self.trash {
            self.trash = false;
            self.trash_selected = None;
            self.trash_messages = None;
        }

        if !self.help
            && self.confirm.is_none()
            && self.purge.is_none()
            && !self.empty_trash
            && self.trash
            && !ctx.text_edit_focused()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
        {
            self.purge = self.trash_selected.clone();
        }

        if !self.help
            && self.confirm.is_none()
            && !self.trash
            && !ctx.text_edit_focused()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
        {
            if self.selecting {
                if !self.checked.is_empty() {
                    self.confirm = Some(Confirm::Many(self.checked.iter().cloned().collect()));
                }
            } else if let Some(key) = self.selected.clone() {
                self.confirm = Some(Confirm::One(key));
            }
        }

        self.header_panel(ui);
        self.status_panel(ui);
        self.list_panel(ui);
        self.detail_panel(ui);
        self.confirm_modal(&ctx);
        self.purge_modal(&ctx);
        self.empty_trash_modal(&ctx);
        crate::modules::history::ui::widgets::click_ripple(&ctx);
    }
}

pub(crate) fn theme_preference(key: &str) -> egui::ThemePreference {
    match key {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    }
}

/// Dois projetos com o mesmo nome em pastas diferentes ganham o pai no rótulo
/// (`work/app` e `pessoal/app`), para não ficarem idênticos no filtro.
pub(crate) fn disambiguate_projects(projects: &mut [(String, String)]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (_, label) in projects.iter() {
        *seen.entry(label.clone()).or_default() += 1;
    }
    for (path, label) in projects.iter_mut() {
        if seen.get(label.as_str()).copied().unwrap_or(0) < 2 {
            continue;
        }
        let parent = std::path::Path::new(path.trim_end_matches(['/', '\\']))
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        if let Some(parent) = parent {
            *label = format!("{parent}/{label}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_name_projects_get_parent() {
        let mut list = vec![
            ("/a/work/app".to_string(), "app".to_string()),
            ("/a/home/app".to_string(), "app".to_string()),
            ("/a/solo".to_string(), "solo".to_string()),
        ];
        disambiguate_projects(&mut list);
        assert_eq!(list[0].1, "work/app");
        assert_eq!(list[1].1, "home/app");
        assert_eq!(list[2].1, "solo");
    }
}
