//! Tela de Configurações: editor padrão e notificações.

use eframe::egui;
use egui::{Frame, Margin, RichText, Stroke, Ui};

use crate::app::{App, Module};
use crate::theme;
use crate::ui::widgets::section_title;

/// Editores conhecidos: (nome, comando).
const EDITORS: [(&str, &str); 9] = [
    ("VS Code", "code"),
    ("Cursor", "cursor"),
    ("Antigravity", "antigravity"),
    ("Trae", "trae"),
    ("Windsurf", "windsurf"),
    ("Zed", "zed"),
    ("Sublime Text", "subl"),
    ("Kate", "kate"),
    ("Neovim (terminal)", "nvim"),
];

impl App {
    pub(crate) fn settings_ui(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(28, 20))
                    .show(ui, |ui| {
                        ui.set_max_width(720.0);
                        section(ui, "Aparência", |ui| self.appearance_ui(ui));
                        section(ui, "Editor padrão", |ui| self.editor_ui(ui));
                        section(ui, "Notificações", |ui| {
                            ui.checkbox(
                                &mut self.alerts.enabled,
                                "Avisar quando CPU, temperatura ou disco passarem do limite",
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Limiares")
                                    .font(theme::ui(12.0))
                                    .color(theme::faint()),
                            );
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("CPU acima de").color(theme::dim()));
                                ui.add(
                                    egui::DragValue::new(&mut self.alerts.cpu_limit)
                                        .range(50.0..=100.0)
                                        .suffix("%"),
                                );
                                ui.add_space(10.0);
                                ui.label(RichText::new("temperatura acima de").color(theme::dim()));
                                ui.add(
                                    egui::DragValue::new(&mut self.alerts.temp_limit)
                                        .range(40.0..=110.0)
                                        .suffix(" °C"),
                                );
                                ui.add_space(10.0);
                                ui.label(RichText::new("disco acima de").color(theme::dim()));
                                ui.add(
                                    egui::DragValue::new(&mut self.alerts.disk_limit)
                                        .range(50.0..=99.0)
                                        .suffix("%"),
                                );
                            });
                            ui.add_space(6.0);
                            if let Some(left) = self.alerts.muted_for() {
                                ui.label(
                                    RichText::new(format!(
                                        "Silenciado por mais {} min",
                                        left.as_secs() / 60 + 1
                                    ))
                                    .font(theme::mono(11.0))
                                    .color(theme::faint()),
                                );
                            } else if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Silenciar por 1 h").font(theme::ui(12.0)),
                                    )
                                    .corner_radius(8),
                                )
                                .on_hover_text(
                                    "Os avisos do Monitor voltam sozinhos depois de 1 hora",
                                )
                                .clicked()
                            {
                                self.alerts.mute();
                            }
                            ui.add_space(10.0);
                            self.repos.github.notifications_ui(ui);
                        });
                        #[cfg(target_os = "linux")]
                        section(ui, "Máquinas virtuais", |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Pasta dos backups").color(theme::dim()));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.vms.backup_dir)
                                        .font(theme::mono(12.0))
                                        .desired_width(320.0),
                                );
                            });
                        });
                        section(ui, "Janela", |ui| {
                            ui.checkbox(
                                &mut self.system_titlebar,
                                "Usar a barra de título do sistema",
                            );
                            ui.add_space(8.0);
                            ui.label(RichText::new("Ao fechar a janela").color(theme::dim()));
                            ui.horizontal(|ui| {
                                for (label, key) in [
                                    ("Perguntar", "ask"),
                                    (self.keep_label(), "minimize"),
                                    ("Fechar", "quit"),
                                ] {
                                    if choice(ui, label, self.close_action == key) {
                                        self.close_action = key.to_string();
                                    }
                                }
                            });
                            if self.system_titlebar != self.saved_decorations() {
                                ui.label(
                                    RichText::new("Vale ao reabrir o app.")
                                        .font(theme::ui(12.0))
                                        .color(theme::faint()),
                                );
                            }
                        });
                        section(ui, "Atualizações", |ui| {
                            use std::sync::atomic::Ordering;
                            let mut on = self.check_updates.load(Ordering::Relaxed);
                            if ui
                                .checkbox(
                                    &mut on,
                                    "Procurar versão nova no GitHub (ao abrir e a cada 6 h)",
                                )
                                .changed()
                            {
                                self.check_updates.store(on, Ordering::Relaxed);
                            }
                            ui.label(
                                RichText::new(format!(
                                    "Versão instalada: {}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .font(theme::mono(11.5))
                                .color(theme::faint()),
                            );
                        });
                        section(ui, "Módulos do menu", |ui| {
                            ui.label(
                                RichText::new("Escolha o que aparece no menu lateral.")
                                    .color(theme::dim()),
                            );
                            for module in Module::ALL.iter().copied() {
                                let key = module.key();
                                let mut visible =
                                    !self.hidden_modules.iter().any(|hidden| hidden == key);
                                if ui.checkbox(&mut visible, module.title()).changed() {
                                    if visible {
                                        self.hidden_modules.retain(|hidden| hidden != key);
                                    } else {
                                        if !self.hidden_modules.iter().any(|hidden| hidden == key) {
                                            self.hidden_modules.push(key.to_string());
                                        }
                                        if self.module == module {
                                            self.module = Module::Monitor;
                                        }
                                    }
                                }
                            }
                            ui.label(
                                RichText::new(
                                    "O Mouse só entra no menu quando um modelo compatível está ligado.",
                                )
                                .font(theme::ui(11.0))
                                .color(theme::faint()),
                            );
                        });
                        section(ui, "Idioma", |ui| {
                            ui.label(
                                RichText::new("Português (Brasil) · outros idiomas em breve")
                                    .color(theme::faint()),
                            );
                        });
                    });
            });
    }

    fn appearance_ui(&mut self, ui: &mut Ui) {
        use egui::ThemePreference as T;
        ui.label(RichText::new("Modo").color(theme::dim()));
        ui.add_space(4.0);
        let mut mode = self.theme;
        ui.horizontal(|ui| {
            for (value, label) in [
                (T::System, "Seguir o sistema"),
                (T::Light, "Claro"),
                (T::Dark, "Escuro"),
            ] {
                if choice(ui, label, mode == value) {
                    mode = value;
                }
            }
        });
        ui.add_space(12.0);
        ui.label(RichText::new("Cor de destaque").color(theme::dim()));
        ui.add_space(4.0);
        let mut accent = None;
        ui.horizontal_wrapped(|ui| {
            for (key, name, dark, light) in theme::ACCENTS {
                let color = if theme::is_light() { light } else { dark };
                let active = theme::accent_key() == key;
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(96.0, 34.0), egui::Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(
                    rect,
                    9.0,
                    if active || response.hovered() {
                        theme::hover()
                    } else {
                        theme::raised()
                    },
                );
                ui.painter().rect_stroke(
                    rect,
                    9.0,
                    Stroke::new(
                        if active { 2.0 } else { 1.0 },
                        if active { color } else { theme::hairline() },
                    ),
                    egui::StrokeKind::Inside,
                );
                ui.painter().circle_filled(
                    egui::pos2(rect.left() + 17.0, rect.center().y),
                    7.0,
                    color,
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 31.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    name,
                    theme::ui(12.5),
                    theme::text(),
                );
                if response.clicked() {
                    accent = Some(key);
                }
            }
        });
        let ctx = self.ctx.clone();
        let mode_changed = mode != self.theme;
        if mode_changed {
            self.theme = mode;
            ctx.set_theme(mode);
        }
        if let Some(key) = accent {
            theme::set_accent(key);
        }
        if mode_changed || accent.is_some() {
            theme::apply_palette(&ctx, theme::resolve(&ctx, self.theme));
        }
    }

    fn editor_ui(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Usado por \"Abrir no editor\" em Repositórios.")
                .font(theme::ui(12.0))
                .color(theme::faint()),
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            for (name, command) in EDITORS {
                let installed = crate::proc::on_path(command);
                let active = self.repos.editor == command;
                let label = if installed {
                    name.to_string()
                } else {
                    format!("{name} (não instalado)")
                };
                let text = RichText::new(label).font(theme::ui(12.5)).color(if active {
                    theme::accent()
                } else if installed {
                    theme::text()
                } else {
                    theme::faint()
                });
                let button = egui::Button::new(text)
                    .fill(theme::lit(
                        ui,
                        if active {
                            theme::accent_soft()
                        } else {
                            theme::raised()
                        },
                    ))
                    .stroke(Stroke::new(1.0, theme::hairline()))
                    .corner_radius(8);
                if ui.add(button).on_hover_text(command).clicked() {
                    self.repos.editor = command.to_string();
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Comando").color(theme::dim()));
            ui.add(
                egui::TextEdit::singleline(&mut self.repos.editor)
                    .font(theme::mono(12.0))
                    .hint_text("ex.: code -n")
                    .desired_width(260.0),
            );
        });
    }
}

fn choice(ui: &mut Ui, label: &str, active: bool) -> bool {
    let text = RichText::new(label).font(theme::ui(12.5)).color(if active {
        theme::accent()
    } else {
        theme::text()
    });
    ui.add(
        egui::Button::new(text)
            .fill(theme::lit(
                ui,
                if active {
                    theme::accent_soft()
                } else {
                    theme::raised()
                },
            ))
            .stroke(Stroke::new(1.0, theme::hairline()))
            .corner_radius(8),
    )
    .clicked()
}

fn section(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::raised())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(14)
        .inner_margin(Margin::same(18))
        .shadow(theme::shadow_card())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, title);
            body(ui);
        });
    ui.add_space(14.0);
}
