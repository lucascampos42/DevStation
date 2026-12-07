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
    pub(crate) rail_expanded: bool,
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
        let repos = Repos::new(ctx.clone(), settings.repos_root.clone());
        let tools = Tools::new(ctx.clone());
        let system = System::new(ctx.clone());
        let history = History::new(&ctx);
        let rail_expanded = settings.rail_expanded;
        Self {
            module: Module::from_key(&settings.module),
            theme,
            monitor,
            docker,
            repos,
            tools,
            system,
            history,
            rail_expanded,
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
            module: self.module.key().to_string(),
            repos_root: self.repos.root.clone(),
            rail_expanded: self.rail_expanded,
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
        const DIGITS: [egui::Key; 6] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
        ];
        if let Some(index) = DIGITS
            .iter()
            .position(|key| self.ctx.input(|i| i.key_pressed(*key)))
        {
            self.module = Module::ALL[index];
        } else if self.ctx.input(|i| i.key_pressed(egui::Key::R)) && !self.ctx.text_edit_focused() {
            match self.module {
                Module::Monitor => {}
                Module::Docker => self.docker.refresh(),
                Module::System => self.system.refresh(),
                Module::Repos => self.repos.refresh(),
                Module::Tools => self.tools.refresh(),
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
                for module in Module::ALL {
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
    }
}
