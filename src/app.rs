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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Module {
    Monitor,
    Docker,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    System,
    Repos,
    GitHub,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Vms,
    Services,
    Keyboard,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Mouse,
    Rgb,
    History,
    /// Fica no rodapé do menu, fora de `ALL`.
    Settings,
}

impl Module {
    /// Sistema (pacman, flatpak, journal, systemd), VMs (libvirt) e Mouse (USB direto) só existem no Linux.
    /// Ordem do menu: visão geral, serviços e dev, periféricos, histórico.
    #[cfg(target_os = "linux")]
    pub(crate) const ALL: &[Module] = &[
        Module::Monitor,
        Module::System,
        Module::Services,
        Module::Repos,
        Module::GitHub,
        Module::Docker,
        Module::Vms,
        Module::Keyboard,
        Module::Mouse,
        Module::Rgb,
        Module::History,
    ];
    #[cfg(not(target_os = "linux"))]
    pub(crate) const ALL: &[Module] = &[
        Module::Monitor,
        Module::Repos,
        Module::GitHub,
        Module::Docker,
        Module::Keyboard,
        Module::Rgb,
        Module::History,
    ];

    /// Bloco do menu em que o módulo fica, para separar com uma linha.
    pub(crate) fn group(self) -> u8 {
        match self {
            Module::Monitor | Module::System | Module::Services => 0,
            Module::Repos | Module::GitHub | Module::Docker | Module::Vms => 1,
            Module::Keyboard | Module::Mouse | Module::Rgb => 2,
            Module::History => 3,
            Module::Settings => 4,
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Module::Monitor => "Monitor do sistema",
            Module::Docker => "Docker",
            Module::Vms => "Máquinas virtuais",
            Module::Services => "Serviços",
            Module::System => "Sistema",
            Module::Keyboard => "Teclado",
            Module::Mouse => "Mouse",
            Module::Rgb => "RGB do PC",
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
            Module::Services => "Playit.gg e Palworld Server (systemd --user)",
            Module::System => "Atualizações, pacotes, ferramentas e GPU",
            Module::Keyboard => "Atuação, função e cor das teclas",
            Module::Mouse => "Iluminação, taxa de atualização e botões",
            Module::Rgb => "Placa-mãe, memória e GPU via OpenRGB",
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
            Module::Services => "services",
            Module::System => "system",
            Module::Keyboard => "keyboard",
            Module::Mouse => "mouse",
            Module::Rgb => "rgb",
            Module::Repos => "repos",
            Module::GitHub => "github",
            Module::History => "history",
            Module::Settings => "settings",
        }
    }

    /// Mantida para quando a abertura voltar a respeitar o último módulo.
    #[allow(dead_code)]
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
    pub(crate) services: crate::modules::services::Services,
    pub(crate) repos: Repos,
    pub(crate) tools: Tools,
    pub(crate) system: System,
    pub(crate) gpu: crate::modules::gpu::Gpu,
    pub(crate) keyboard: crate::modules::keyboard::Keyboard,
    pub(crate) mouse: crate::modules::mouse::Mouse,
    pub(crate) rgb: crate::modules::rgb::Rgb,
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
    /// `ask`, `minimize` ou `quit`; mudável em Configurações.
    pub(crate) close_action: String,
    /// Chaves dos módulos que a pessoa escondeu no menu lateral.
    pub(crate) hidden_modules: Vec<String>,
    close_prompt: bool,
    close_remember: bool,
    /// Fechar de verdade, sem perguntar de novo.
    quitting: bool,
    /// Fechando a janela para ficar só na bandeja.
    hidden: bool,
    textures: Textures,
    #[cfg(target_os = "linux")]
    tray: Option<crate::tray::Tray>,
}

impl App {
    pub(crate) fn new(ctx: &egui::Context, settings: settings::Settings) -> Self {
        let ctx = ctx.clone();
        let theme = theme_preference(&settings.theme);
        let monitor = Monitor::new(ctx.clone());
        let docker = Docker::new(ctx.clone());
        let mut vms = crate::modules::vms::Vms::new(ctx.clone());
        let services = crate::modules::services::Services::new(ctx.clone());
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
            module: Module::Monitor,
            theme,
            monitor,
            docker,
            vms,
            services,
            repos,
            tools,
            system,
            gpu: crate::modules::gpu::Gpu::default(),
            keyboard: crate::modules::keyboard::Keyboard::new(ctx.clone()),
            mouse: crate::modules::mouse::Mouse::new(ctx.clone(), settings.mouse_buttons),
            rgb: crate::modules::rgb::Rgb::new(ctx.clone(), settings.rgb.clone()),
            history,
            rail_expanded,
            system_tab: 0,
            alerts: crate::alerts::Alerts::new(
                settings.monitor_alerts,
                settings.alert_cpu,
                settings.alert_temp,
                settings.alert_disk,
            ),
            system_titlebar: settings.system_titlebar,
            opened_decorated: settings.system_titlebar,
            check_updates,
            update,
            update_notified: settings.update_notified.clone(),
            palette_open: false,
            palette_query: String::new(),
            palette_focus: false,
            close_action: settings.close_action.clone(),
            hidden_modules: settings.hidden_modules.clone(),
            close_prompt: false,
            close_remember: false,
            quitting: false,
            hidden: false,
            textures: Textures::default(),
            #[cfg(target_os = "linux")]
            // Testes não registram ícone de verdade no D-Bus.
            tray: if cfg!(test) { None } else { crate::tray::Tray::spawn(&ctx) },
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
            alert_cpu: self.alerts.cpu_limit,
            alert_temp: self.alerts.temp_limit,
            alert_disk: self.alerts.disk_limit,
            check_updates: self
                .check_updates
                .load(std::sync::atomic::Ordering::Relaxed),
            update_notified: self.update_notified.clone(),
            vm_backup_dir: self.vms.backup_dir.clone(),
            system_titlebar: self.system_titlebar,
            close_action: self.close_action.clone(),
            hidden_modules: self.hidden_modules.clone(),
            rgb: self.rgb.saved.clone(),
            mouse_buttons: self.mouse.saved,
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
    /// Ctrl+1..9 e Ctrl+0 abrem um módulo; Ctrl+R relê o que o módulo mostra.
    fn shortcuts(&mut self) {
        let command = self.ctx.input(|i| i.modifiers.command || i.modifiers.ctrl);
        if !command {
            return;
        }
        const DIGITS: [egui::Key; 10] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
            egui::Key::Num0,
        ];
        if let Some(module) = DIGITS
            .iter()
            .position(|key| self.ctx.input(|i| i.key_pressed(*key)))
            .and_then(|index| self.visible_modules().get(index).copied())
        {
            self.module = module;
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
                Module::Services => self.services.refresh(),
                Module::Keyboard => self.keyboard.refresh(),
                Module::Mouse => self.mouse.refresh(),
                Module::Rgb => self.rgb.refresh(),
                Module::System => {
                    self.system.refresh();
                    self.system.refresh_logs();
                    self.tools.refresh();
                    self.gpu.refresh();
                }
                Module::GitHub => self.repos.github.refresh(),
                Module::Repos => {
                    self.repos.refresh();
                    self.repos.reopen();
                }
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
        self.close_prompt();
        crate::ui::widgets::click_ripple(&self.ctx);
        crate::ui::widgets::theme_sweep(&self.ctx);
    }

    /// Roda também com a janela minimizada ou coberta, quando `ui` não roda.
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let minimized = self.ctx.input(|i| i.viewport().minimized == Some(true));
        self.set_pace(!minimized);
        #[cfg(target_os = "linux")]
        self.watch_tray();
        self.watch_close();
        self.watch_alerts();
        self.watch_update();
        self.rgb.restore();
        // Módulo escondido (ou mouse desligado) não pode ficar aberto.
        if self.module != Module::Settings && !self.shows(self.module) {
            if self.module == Module::Mouse {
                self.mouse.forget();
            }
            self.module = self
                .visible_modules()
                .first()
                .copied()
                .unwrap_or(Module::Settings);
        }
    }

    fn output_hook(&mut self, _ctx: &egui::Context, output: &mut egui::FullOutput) {
        self.textures.track(&mut output.textures_delta);
    }
}

impl App {
    /// Qualquer módulo pode ser escondido; Mouse ainda some sem aparelho ligado.
    pub(crate) fn shows(&self, module: Module) -> bool {
        if module == Module::Settings || self.hidden_modules.iter().any(|key| key == module.key()) {
            return false;
        }
        module != Module::Mouse || self.mouse.is_present()
    }

    /// Módulos do menu, na ordem em que aparecem e com os escondidos de fora.
    pub(crate) fn visible_modules(&self) -> Vec<Module> {
        Module::ALL
            .iter()
            .copied()
            .filter(|module| self.shows(*module))
            .collect()
    }

    /// Só consulta com frequência o que está na tela.
    fn set_pace(&self, visible: bool) {
        self.monitor.set_interval(if !visible {
            15_000
        } else if self.module == Module::Monitor {
            1_000
        } else {
            3_000
        });
        // O Ctrl+K também lista os containers.
        let docker =
            self.module == Module::Docker || (self.palette_open && self.shows(Module::Docker));
        self.docker.set_active(visible && docker);
        self.vms.set_active(visible && self.module == Module::Vms);
        self.services
            .set_active(visible && self.module == Module::Services);
    }

    /// Painel Ctrl+K: monta as entradas de cada módulo e aplica a escolhida.
    fn palette(&mut self) {
        if !self.palette_open {
            return;
        }
        let mut items: Vec<crate::ui::palette::Item> = self
            .visible_modules()
            .into_iter()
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
        let containers = if self.shows(Module::Docker) {
            self.docker.entries()
        } else {
            Vec::new()
        };
        for container in containers {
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
        let query = self.palette_query.clone();
        for hit in self.repos.code_hits(&query) {
            items.push(crate::ui::palette::Item {
                label: format!("{}:{}", short_path(&hit.file), hit.line),
                detail: hit.text,
                action: crate::ui::palette::Action::Code {
                    file: hit.file,
                    line: hit.line,
                },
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
            Some(crate::ui::palette::Action::Code { file, line }) => {
                self.repos.open_at(&file, line);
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

    /// Ordens da bandeja: reabre (restaura a janela) ou sai de vez.
    #[cfg(target_os = "linux")]
    fn watch_tray(&mut self) {
        while let Some(event) = self.tray.as_ref().and_then(crate::tray::Tray::poll) {
            match event {
                crate::tray::Event::Open => {
                    self.ctx
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                crate::tray::Event::Quit => self.quit(),
            }
        }
    }

    /// Fechar a janela pergunta, vai para a bandeja ou sai, conforme a preferência.
    fn watch_close(&mut self) {
        if !self.ctx.input(|i| i.viewport().close_requested()) || self.quitting || self.hidden {
            return;
        }
        match self.close_action.as_str() {
            "quit" => {
                self.quitting = true;
                self.save_now();
            }
            // A janela já está fechando: basta marcar que o app continua.
            "minimize" if self.has_tray() => self.hide(),
            "minimize" => self.minimize(),
            _ => {
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.close_prompt = true;
            }
        }
    }

    fn close_prompt(&mut self) {
        if !self.close_prompt {
            return;
        }

        let tray = self.has_tray();
        let keep = self.keep_label();
        let mut decision: Option<&str> = None;
        egui::Modal::new(egui::Id::unique("close-prompt"))
            .frame(
                egui::Frame::new()
                    .fill(theme::raised())
                    .stroke(egui::Stroke::new(1.0, theme::hairline()))
                    .corner_radius(14).shadow(theme::shadow_float())
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(&self.ctx, |ui| {
                ui.set_width(440.0);
                ui.label(
                    egui::RichText::new("Fechar o DevStation?")
                        .font(theme::display(22.0))
                        .color(theme::text()),
                );
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(
                        if tray {
                            "Na bandeja, ele some da barra e continua rodando: alertas do Monitor e avisos do GitHub seguem chegando, e o ícone reabre a janela."
                        } else {
                            "Minimizado, ele continua rodando: alertas do Monitor e avisos do GitHub seguem chegando."
                        },
                    )
                    .font(theme::ui(13.0))
                    .color(theme::dim()),
                );
                ui.add_space(12.0);
                ui.checkbox(&mut self.close_remember, "Lembrar minha escolha");
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button(keep).clicked() {
                        decision = Some("minimize");
                    }
                    if ui.button("Fechar").clicked() {
                        decision = Some("quit");
                    }
                    if ui.button("Cancelar").clicked() {
                        decision = Some("cancel");
                    }
                });
            });

        let Some(decision) = decision else {
            return;
        };
        self.close_prompt = false;
        if self.close_remember && decision != "cancel" {
            self.close_action = decision.to_string();
        }
        match decision {
            "minimize" if tray => {
                self.hide();
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            "minimize" => self.minimize(),
            "quit" => self.quit(),
            _ => {}
        }
    }

    fn minimize(&self) {
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }

    fn quit(&mut self) {
        self.quitting = true;
        self.save_now();
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// O salvamento atrasado não roda depois que a janela some.
    fn save_now(&mut self) {
        let current = self.snapshot();
        if current != self.saved && current.save().is_ok() {
            self.saved = current;
        }
    }

    fn hide(&mut self) {
        self.hidden = true;
        // Sem janela, `logic` não roda mais para desacelerar as consultas.
        self.set_pace(false);
        self.save_now();
    }

    fn has_tray(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.tray.is_some();
        #[cfg(not(target_os = "linux"))]
        false
    }

    /// Sem bandeja não há por onde reabrir, então a janela só minimiza.
    pub(crate) fn keep_label(&self) -> &'static str {
        if self.has_tray() {
            "Manter na bandeja"
        } else {
            "Minimizar"
        }
    }

    /// Com a janela encerrada, segue avisando até a bandeja mandar reabrir
    /// (`true`) ou sair.
    pub(crate) fn wait_in_tray(&mut self) -> bool {
        #[cfg(target_os = "linux")]
        while self.hidden {
            match self.tray.as_ref().and_then(crate::tray::Tray::wait) {
                Some(crate::tray::Event::Open) => {
                    self.hidden = false;
                    self.opened_decorated = self.system_titlebar;
                    self.textures.resend = true;
                    return true;
                }
                Some(crate::tray::Event::Quit) => {
                    self.save_now();
                    return false;
                }
                None => {
                    self.watch_alerts();
                    self.watch_update();
                }
            }
        }
        false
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

/// Cópia das texturas que o egui já mandou. Ele só envia cada uma uma vez, e a
/// janela recriada ao sair da bandeja começa sem nenhuma.
#[derive(Default)]
struct Textures {
    whole: std::collections::HashMap<egui::TextureId, egui::epaint::ImageDelta>,
    resend: bool,
}

impl Textures {
    fn track(&mut self, delta: &mut egui::TexturesDelta) {
        use egui::epaint::ImageData;
        for (id, changes) in &delta.set {
            for change in changes {
                let Some([x, y]) = change.pos else {
                    self.whole.insert(*id, change.clone());
                    continue;
                };
                let Some(whole) = self.whole.get_mut(id) else {
                    continue;
                };
                let (ImageData::Color(whole), ImageData::Color(patch)) =
                    (&mut whole.image, &change.image);
                let whole = std::sync::Arc::make_mut(whole);
                let [width, height] = patch.resolution();
                for row in 0..height {
                    let to = (y + row) * whole.resolution()[0] + x;
                    whole.pixels_mut()[to..to + width]
                        .copy_from_slice(&patch.pixels()[row * width..(row + 1) * width]);
                }
            }
        }
        if std::mem::take(&mut self.resend) {
            for (id, whole) in &self.whole {
                delta.push(*id, whole.clone());
            }
        }
        for id in &delta.free {
            self.whole.remove(id);
        }
    }
}

/// Caminho curto para o painel de busca: duas últimas pastas e o arquivo.
fn short_path(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    match parts.len() {
        0 => path.to_string(),
        1 => parts[0].to_string(),
        n => parts[n - 2..].join("/"),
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

    #[test]
    fn menu_groups_modules_in_blocks() {
        assert!(
            Module::ALL
                .windows(2)
                .all(|pair| pair[0].group() <= pair[1].group())
        );
    }

    #[test]
    fn hidden_modules_leave_the_menu() {
        let ctx = egui::Context::default();
        let settings = settings::Settings {
            hidden_modules: vec!["github".to_string(), "docker".to_string()],
            ..Default::default()
        };
        let app = App::new(&ctx, settings);
        let visible = app.visible_modules();
        assert!(!visible.contains(&Module::GitHub));
        assert!(!visible.contains(&Module::Docker));
        assert!(visible.contains(&Module::Repos));
        assert_eq!(visible[0], Module::Monitor);
    }

    #[test]
    fn new_window_gets_whole_textures() {
        use egui::epaint::{ImageData, ImageDelta};
        let id = egui::TextureId::Managed(0);
        let image = |size, color| egui::ColorImage::filled(size, color);
        let options = egui::TextureOptions::LINEAR;
        let (black, white) = (egui::Color32::BLACK, egui::Color32::WHITE);
        let mut textures = Textures::default();
        let mut delta = egui::TexturesDelta::default();
        delta.push(id, ImageDelta::full(image([3, 3], black), options));
        textures.track(&mut delta);
        delta.clear();
        delta.push(
            id,
            ImageDelta::partial([1, 1], image([2, 1], white), options),
        );
        textures.track(&mut delta);

        textures.resend = true;
        delta.clear();
        textures.track(&mut delta);
        let sent = &delta.set[&id][0];
        let ImageData::Color(sent_image) = &sent.image;
        assert!(sent.pos.is_none());
        let lit: Vec<usize> = (0..9)
            .filter(|i| sent_image.pixels()[*i] == white)
            .collect();
        assert_eq!(lit, [4, 5]);
        assert!(!textures.resend);
        delta.clear();
    }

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

        // Sem mouse compatível ligado, o módulo não aparece.
        assert!(!app.shows(Module::Mouse));
        assert!(app.shows(Module::Keyboard));

        // Abas do Sistema além da primeira, como a de GPU.
        app.module = Module::System;
        for tab in 1..4 {
            app.system_tab = tab;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 600.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.content_panel(ui));
            output.textures_delta.clear();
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
