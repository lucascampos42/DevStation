//! Tela de Configurações: editor padrão e notificações.

use eframe::egui;
use egui::{Frame, Margin, RichText, Stroke, Ui};

use crate::app::App;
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
                        section(ui, "Editor padrão", |ui| self.editor_ui(ui));
                        section(ui, "Notificações", |ui| {
                            ui.checkbox(
                                &mut self.alerts.enabled,
                                "Avisar quando CPU, temperatura ou disco passarem do limite",
                            );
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
                        section(ui, "Idioma", |ui| {
                            ui.label(
                                RichText::new("Português (Brasil) · outros idiomas em breve")
                                    .color(theme::faint()),
                            );
                        });
                    });
            });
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
                    .fill(if active {
                        theme::accent_soft()
                    } else {
                        theme::raised()
                    })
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

fn section(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::raised())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(14)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, title);
            body(ui);
        });
    ui.add_space(14.0);
}
