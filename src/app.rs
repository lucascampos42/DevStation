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
    System,
    Repos,
    Tools,
    History,
}

impl Module {
    pub(crate) const ALL: [Module; 6] = [
        Module::Monitor,
        Module::Docker,
        Module::System,
        Module::Repos,
        Module::Tools,
        Module::History,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Module::Monitor => "Monitor do sistema",
            Module::Docker => "Docker",
            Module::System => "Sistema",
            Module::Repos => "Repositórios",
            Module::Tools => "Ferramentas",
            Module::History => "Histórico",
        }
    }

    pub(crate) fn hint(self) -> &'static str {
        match self {
            Module::Monitor => "CPU, memória, GPU, discos e rede",
            Module::Docker => "Containers, imagens, volumes e logs",
            Module::System => "Atualizações, pacotes e manutenção",
            Module::Repos => "Git, status, branches e alterações",
            Module::Tools => "Serviços, processos e ferramentas",
            Module::History => "Suas conversas com agentes de código",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Module::Monitor => "monitor",
            Module::Docker => "docker",
            Module::System => "system",
            Module::Repos => "repos",
            Module::Tools => "tools",
            Module::History => "history",
        }
    }

    pub(crate) fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|module| module.key() == key)
            .unwrap_or(Module::Monitor)
    }
}

pub(crate) struct App {
    pub(crate) module: Module,
    pub(crate) theme: egui::ThemePreference,
    pub(crate) monitor: Monitor,
    pub(crate) docker: Docker,
    pub(crate) repos: Repos,
    pub(crate) tools: Tools,
    pub(crate) system: System,
    pub(crate) history: History,
    pub(crate) ctx: egui::Context,
    pub(crate) saved: settings::Settings,
    last_save: Instant,
}

impl App {
    pub(crate) fn new(cc: &eframe::CreationContext<'_>, settings: settings::Settings) -> Self {
        let theme = theme_preference(&settings.theme);
        let monitor = Monitor::new(cc.egui_ctx.clone());
        let docker = Docker::new(cc.egui_ctx.clone());
        let repos = Repos::new(cc.egui_ctx.clone(), settings.repos_root.clone());
        let tools = Tools::new(cc.egui_ctx.clone());
        let system = System::new(cc.egui_ctx.clone());
        let history = History::new(cc);
        Self {
            module: Module::from_key(&settings.module),
            theme,
            monitor,
            docker,
            repos,
            tools,
            system,
            history,
            ctx: cc.egui_ctx.clone(),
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
            module: self.module.key().to_string(),
            repos_root: self.repos.root.clone(),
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

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
        crate::ui::widgets::click_ripple(&self.ctx);
    }
}

pub(crate) fn theme_preference(key: &str) -> egui::ThemePreference {
    match key {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    }
}
