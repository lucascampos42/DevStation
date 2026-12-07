//! Histórico de conversas, derivado do chathist (MIT): o app inteiro virou um
//! módulo do DevStation. Só o conteúdo é desenhado aqui; rail e cabeçalho são
//! os do DevStation.

use eframe::egui;
use egui::{Align, Layout, Margin, RichText, Ui};

pub(crate) mod app;
mod colors;
pub(crate) mod essentials;
pub(crate) mod export;
pub(crate) mod filters;
pub(crate) mod model;
pub(crate) mod search;
pub(crate) mod settings;
pub(crate) mod sources;
pub(crate) mod ui;
pub(crate) mod update;

use crate::theme;
use crate::ui::widgets::{pill, tabs};

pub(crate) struct History {
    app: app::App,
}

impl History {
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        Self {
            app: app::App::new(ctx, settings::Settings::load()),
        }
    }

    pub(crate) fn reload(&mut self) {
        self.app.reload();
    }

    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        self.app.refresh_visible();
        self.app.ensure_detail();
        let ctx = ui.ctx().clone();

        let mut view = match self.app.view {
            app::View::History => 0,
            app::View::Essentials => 1,
        };
        egui::Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    tabs(ui, &["Histórico", "Essenciais"], &mut view);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(
                                RichText::new("?").font(theme::ui(13.0)).color(theme::dim()),
                            ))
                            .on_hover_text("Ajuda e atalhos (F1)")
                            .clicked()
                        {
                            self.app.help = true;
                        }
                        if ui
                            .add(egui::Button::new(
                                RichText::new("Atualizar")
                                    .font(theme::ui(12.5))
                                    .color(theme::text()),
                            ))
                            .on_hover_text("Relê as conversas (F5)")
                            .clicked()
                        {
                            self.app.reload();
                        }
                        if self.app.view == app::View::History {
                            pill(
                                ui,
                                &format!("{} conversas", self.app.sessions.len()),
                                theme::accent(),
                                theme::accent_soft(),
                            );
                        }
                    });
                });
            });
        let new_view = if view == 1 {
            app::View::Essentials
        } else {
            app::View::History
        };
        if new_view != self.app.view {
            self.app.view = new_view;
            if new_view == app::View::Essentials {
                self.app.trash = false;
            }
            self.app.status.clear();
        }

        // Atalhos: F5 recarrega, F1 abre a ajuda, Esc limpa a seleção.
        if !self.app.modal_open() {
            if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
                self.app.reload();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
                self.app.help = !self.app.help;
            }
            if !ctx.text_edit_focused() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                if self.app.selecting {
                    self.app.exit_selecting();
                } else if self.app.trash {
                    self.app.trash = false;
                    self.app.trash_selected = None;
                    self.app.trash_messages = None;
                }
            }
        }
        // Delete pede confirmação antes de mover para a lixeira, como no
        // chathist original.
        if !self.app.help
            && self.app.confirm.is_none()
            && self.app.purge.is_none()
            && !self.app.empty_trash
            && !ctx.text_edit_focused()
            && ctx.input(|i| i.key_pressed(egui::Key::Delete))
        {
            if self.app.trash {
                self.app.purge = self.app.trash_selected.clone();
            } else if self.app.selecting {
                if !self.app.checked.is_empty() {
                    self.app.confirm = Some(app::Confirm::Many(
                        self.app.checked.iter().cloned().collect(),
                    ));
                }
            } else if let Some(key) = self.app.selected.clone() {
                self.app.confirm = Some(app::Confirm::One(key));
            }
        }

        // A cópia não atualiza o próprio índice em `ui`, só em `reload`; ao
        // voltar para a janela, relê para pegar conversas novas.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if focused && !self.app.focused {
            self.app.reload();
        }
        self.app.focused = focused;

        self.app.status_panel(ui);
        self.app.list_panel(ui);
        self.app.detail_panel(ui);
        self.app.confirm_modal(&ctx);
        self.app.purge_modal(&ctx);
        self.app.empty_trash_modal(&ctx);
        if self.app.help {
            self.app.show_help(&ctx);
        }
    }
}
