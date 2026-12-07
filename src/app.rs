//! Estado do app e a lógica que não desenha nada.

use std::time::{Duration, Instant};

use eframe::egui;

use crate::modules::docker::Docker;
use crate::modules::history::History;
use crate::modules::monitor::Monitor;
use crate::modules::repos::Repos;
use crate::modules::system::System;
use crate::modules::tools::Tools;
use crate::{settings, theme};

/// Módulo aberto no rail esquerdo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Module {
    Monitor,
    Docker,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    System,
    Repos,
    GitHub,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Vms,
    History,
    /// Fica no rodapé do menu, fora de `ALL`.
    Settings,
}

impl Module {
    /// Sistema (pacman, flatpak, journal, systemd) e VMs (libvirt) só existem no Linux.
    #[cfg(target_os = "linux")]
    pub(crate) const ALL: &[Module] = &[
        Module::Monitor,
        Module::Repos,
        Module::GitHub,
        Module::Docker,
        Module::Vms,
        Module::History,
        Module::System,
    ];
    #[cfg(not(target_os = "linux"))]
    pub(crate) const ALL: &[Module] = &[
        Module::Monitor,
        Module::Repos,
        Module::GitHub,
        Module::Docker,
        Module::History,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Module::Monitor => "Monitor do sistema",
            Module::Docker => "Docker",
            Module::Vms => "Máquinas virtuais",
            Module::System => "Sistema",
            Module::Repos => "Repositórios",
            Module::GitHub => "GitHub",
            Module::History => "Histórico de IA",
            Module::Settings => "Configurações",
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Module::Monitor => "CPU, memória, GPU, discos e rede",
            Module::Docker => "Containers, imagens, volumes e logs",
            Module::Vms => "QEMU/KVM via libvirt: ligar, desligar e backup",
            Module::System => "Atualizações, pacotes e ferramentas",
            Module::Repos => "Git, status, branches e alterações",
            Module::GitHub => "Projetos, PRs, issues e avisos",
            Module::History => "Conversas com agentes de código",
            Module::Settings => "Editor padrão e notificações",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Module::Monitor => "monitor",
            Module::Docker => "docker",
            Module::Vms => "vms",
            Module::System => "system",
            Module::Repos => "repos",
            Module::GitHub => "github",
            Module::History => "history",
            Module::Settings => "settings",
        }
    }

    pub(crate) fn from_key(key: &str) -> Self {
        let key = if key == "tools" { "system" } else { key };
        if key == Module::Settings.key() {
            return Module::Settings;
        }
        Self::ALL
            .iter()
            .copied()
            .find(|module| module.key() == key)
            .unwrap_or(Module::Monitor)
    }
}

pub(crate) struct App {
    pub(crate) module: Module,
    pub(crate) theme: egui::ThemePreference,
    pub(crate) monitor: Monitor,
    pub(crate) docker: Docker,
    pub(crate) vms: crate::modules::vms::Vms,
    pub(crate) repos: Repos,
    pub(crate) tools: Tools,
    pub(crate) system: System,
    pub(crate) history: History,
    pub(crate) rail_expanded: bool,
    pub(crate) system_tab: usize,
    pub(crate) alerts: crate::alerts::Alerts,
    /// Barra de título do sistema (vale ao reabrir o app).
    pub(crate) system_titlebar: bool,
    /// Como a janela nasceu; não muda até reabrir.
    opened_decorated: bool,
    pub(crate) check_updates: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(crate) update: std::sync::Arc<std::sync::Mutex<Option<crate::update::Release>>>,
    update_notified: String,
    pub(crate) palette_open: bool,
    pub(crate) palette_query: String,
    pub(crate) palette_focus: bool,
    pub(crate) ctx: egui::Context,
    pub(crate) saved: settings::Settings,
    last_save: Instant,
}

impl App {
    pub(crate) fn new(ctx: &egui::Context, settings: settings::Settings) -> Self {
        let ctx = ctx.clone();
        let theme = theme_preference(&settings.theme);
        let monitor = Monitor::new(ctx.clone());
        let docker = Docker::new(ctx.clone());
        let mut vms = crate::modules::vms::Vms::new(ctx.clone());
        vms.backup_dir = settings.vm_backup_dir.clone();
        let mut repos = Repos::new(ctx.clone(), settings.repos_root.clone());
        repos.github.orgs = settings.github_orgs.clone();
        repos.favorites = settings.repo_favorites.clone();
        repos.github.favorites = settings.github_favorites.clone();
        repos.editor = settings.editor.clone();
        repos.github.set_watch_config(settings.github_watch.clone());
        let tools = Tools::new(ctx.clone());
        let system = System::new(ctx.clone());
        let history = History::new(&ctx);
        let rail_expanded = settings.rail_expanded;
        let check_updates =
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(settings.check_updates));
        let update = crate::update::spawn(check_updates.clone(), ctx.clone());
        Self {
            module: Module::from_key(&settings.module),
            theme,
            monitor,
            docker,
            vms,
            repos,
            tools,
            system,
            history,
            rail_expanded,
            system_tab: 0,
            alerts: crate::alerts::Alerts::new(settings.monitor_alerts),
            system_titlebar: settings.system_titlebar,
            opened_decorated: settings.system_titlebar,
            check_updates,
            update,
            update_notified: settings.update_notified.clone(),
            palette_open: false,
            palette_query: String::new(),
            palette_focus: false,
            ctx,
            saved: settings,
            last_save: Instant::now(),
        }
    }

    pub(crate) fn snapshot(&self) -> settings::Settings {
        settings::Settings {
            theme: match self.theme {
                egui::ThemePreference::Light => "light",
                egui::ThemePreference::Dark => "dark",
                egui::ThemePreference::System => "system",
            }
            .to_string(),
            // Maximizada ou em tela cheia, guarda o último tamanho "normal": ao
            // reabrir sem maximizar, a janela não nasce do tamanho da tela.
            window: if self.ctx.input(|i| {
                let vp = i.viewport();
                vp.maximized == Some(true) || vp.fullscreen == Some(true)
            }) {
                self.saved.window
            } else {
                Some(self.ctx.input(|i| i.content_rect().size()).into())
            },
            accent: theme::accent_key().to_string(),
            module: self.module.key().to_string(),
            repos_root: self.repos.root.clone(),
            rail_expanded: self.rail_expanded,
            github_orgs: self.repos.github.orgs.clone(),
            github_watch: self.repos.github.watch_config(),
            repo_favorites: self.repos.favorites.clone(),
            github_favorites: self.repos.github.favorites.clone(),
            editor: self.repos.editor.clone(),
            monitor_alerts: self.alerts.enabled,
            check_updates: self
                .check_updates
                .load(std::sync::atomic::Ordering::Relaxed),
            update_notified: self.update_notified.clone(),
            vm_backup_dir: self.vms.backup_dir.clone(),
            system_titlebar: self.system_titlebar,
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
}

impl App {
    /// Ctrl+1..6 abre um módulo; Ctrl+R relê o que o módulo mostra.
    fn shortcuts(&mut self) {
        let command = self.ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
        if !command {
            return;
        }
        const DIGITS: [egui::Key; 7] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
        ];
        if let Some(module) = DIGITS
            .iter()
            .position(|key| self.ctx.input(|i| i.key_pressed(*key)))
            .and_then(|index| Module::ALL.get(index))
        {
            self.module = *module;
        } else if self.ctx.input(|i| i.key_pressed(egui::Key::Comma)) {
            self.module = Module::Settings;
        } else if self.ctx.input(|i| i.key_pressed(egui::Key::K)) {
            self.palette_open = true;
            self.palette_focus = true;
            self.palette_query.clear();
        } else if self.ctx.input(|i| i.key_pressed(egui::Key::R)) && !self.ctx.text_edit_focused() {
            match self.module {
                Module::Monitor | Module::Settings => {}
                Module::Docker => self.docker.refresh(),
                Module::Vms => self.vms.refresh(),
                Module::System => {
                    self.system.refresh();
                    self.system.refresh_logs();
                    self.tools.refresh();
                }
                Module::GitHub => self.repos.github.refresh(),
                Module::Repos => self.repos.refresh(),
                Module::History => self.history.reload(),
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shortcuts();
        self.persist_settings();

        // Acompanha o tema do sistema enquanto a preferência for "Sistema".
        if self.theme == egui::ThemePreference::System
            && let Some(system) = self.ctx.system_theme()
        {
            let light = system == egui::Theme::Light;
            if light != theme::is_light() {
                theme::apply_palette(&self.ctx, light);
            }
        }

        self.rail_panel(ui);
        self.header_panel(ui);
        self.status_panel(ui);
        self.content_panel(ui);
        if !self.saved_decorations() {
            crate::ui::window::resize_edges(&self.ctx);
        }
        self.palette();
        self.watch_alerts();
        self.watch_update();
        crate::ui::widgets::click_ripple(&self.ctx);
    }
}

impl App {
    /// Painel Ctrl+K: monta as entradas de cada módulo e aplica a escolhida.
    fn palette(&mut self) {
        if !self.palette_open {
            return;
        }
        let mut items: Vec<crate::ui::palette::Item> = Module::ALL
            .iter()
            .copied()
            .map(|module| crate::ui::palette::Item {
                label: module.title().to_string(),
                detail: module.hint().to_string(),
                action: crate::ui::palette::Action::Module(module),
            })
            .collect();
        for repo in self.repos.entries() {
            items.push(crate::ui::palette::Item {
                label: repo.name,
                detail: repo.path.display().to_string(),
                action: crate::ui::palette::Action::Repo(repo.path),
            });
        }
        for container in self.docker.entries() {
            items.push(crate::ui::palette::Item {
                label: container.name,
                detail: container.image,
                action: crate::ui::palette::Action::Container(container.id),
            });
        }
        for (label, key) in self.history.search_items() {
            items.push(crate::ui::palette::Item {
                label,
                detail: "conversa".to_string(),
                action: crate::ui::palette::Action::Session(key),
            });
        }

        let action = crate::ui::palette::show(
            &self.ctx,
            &mut self.palette_open,
            &mut self.palette_query,
            &items,
            self.palette_focus,
        );
        self.palette_focus = false;
        match action {
            Some(crate::ui::palette::Action::Module(module)) => self.module = module,
            Some(crate::ui::palette::Action::Repo(path)) => {
                self.module = Module::Repos;
                self.repos.select_path(&path);
            }
            Some(crate::ui::palette::Action::Container(id)) => {
                self.module = Module::Docker;
                self.docker.select(&id);
            }
            Some(crate::ui::palette::Action::Session(key)) => {
                self.module = Module::History;
                self.history.select(&key);
            }
            None => {}
        }
    }

    /// Avisa uma vez por versão nova; o selo no cabeçalho fica até atualizar.
    fn watch_update(&mut self) {
        let release = self.update.lock().ok().and_then(|guard| guard.clone());
        if let Some(release) = release
            && release.version != self.update_notified
        {
            crate::proc::notify(
                "DevStation: versão nova",
                format!("A versão {} está disponível no GitHub.", release.version),
            );
            self.update_notified = release.version;
        }
    }

    /// Como a janela foi aberta: a troca de barra só vale ao reabrir.
    pub(crate) fn saved_decorations(&self) -> bool {
        self.opened_decorated
    }

    fn watch_alerts(&mut self) {
        if let Some(snap) = self.monitor.snapshot() {
            self.alerts.check(&snap);
        }
    }
}

pub(crate) fn theme_preference(key: &str) -> egui::ThemePreference {
    match key {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Desenha cada módulo numa janela simulada, sem abrir janela de verdade.
    /// Pega pânico de layout e texto que não cabe sem precisar de captura de tela.
    #[test]
    fn every_module_renders_offscreen() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = App::new(&ctx, settings::Settings::default());
        for expanded in [true, false] {
            app.rail_expanded = expanded;
            for size in [egui::vec2(900.0, 600.0), egui::vec2(1280.0, 820.0)] {
                for module in Module::ALL.iter().copied() {
                    app.module = module;
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| {
                        app.rail_panel(ui);
                        app.header_panel(ui);
                        app.status_panel(ui);
                        app.content_panel(ui);
                    });
                    output.textures_delta.clear();
                }
            }
        }

        // O painel Ctrl+K também precisa desenhar sem pânico.
        app.palette_open = true;
        app.palette_query = "repo".to_string();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 820.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            app.rail_panel(ui);
            app.content_panel(ui);
            app.palette();
        });
        output.textures_delta.clear();
    }
}
