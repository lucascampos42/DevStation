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
use crate::ui::widgets::pill;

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

    pub(crate) fn search_items(&self) -> Vec<(String, String)> {
        self.app
            .sessions
            .iter()
            .take(80)
            .map(|session| {
                (
                    format!("{} · {}", session.title_or_id(), session.project_name()),
                    session.key(),
                )
            })
            .collect()
    }

    pub(crate) fn select(&mut self, key: &str) {
        self.app.view = app::View::History;
        self.app.trash = false;
        self.app.selected = Some(key.to_string());
    }

    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        self.app.view = app::View::History;
        self.app.refresh_visible();
        self.app.ensure_detail();
        self.app.persist_settings();
        let ctx = ui.ctx().clone();
        self.app.keyboard_nav(&ctx);

        egui::Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Conversas")
                            .font(theme::display(16.0))
                            .color(theme::text()),
                    );
                    ui.add_space(8.0);
                    pill(
                        ui,
                        &format!("{}", self.app.sessions.len()),
                        theme::accent(),
                        theme::accent_soft(),
                    );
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
                        if !self.app.warnings.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} fonte(s) com falha",
                                    self.app.warnings.len()
                                ))
                                .font(theme::ui(12.0))
                                .color(theme::danger()),
                            )
                            .on_hover_text(self.app.warnings.join("\n"));
                        }
                        if self.app.index_is_capped() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("busca no texto parcial")
                                    .font(theme::ui(12.0))
                                    .color(theme::faint()),
                            )
                            .on_hover_text(
                                "O índice passou de 64 MiB: conversas antigas podem não ser \
                                 achadas pelo conteúdo, só por título e projeto.",
                            );
                        }
                        if !self.app.status.is_empty() {
                            ui.add_space(10.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.app.status)
                                        .font(theme::ui(12.0))
                                        .color(theme::dim()),
                                )
                                .truncate(),
                            )
                            .on_hover_text(&self.app.status);
                        }
                    });
                });
            });

        // Atalhos: F5 recarrega, F1 abre a ajuda.
        if !self.app.modal_open() {
            if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
                self.app.reload();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
                self.app.help = !self.app.help;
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

        self.app.list_panel(ui);
        self.app.detail_panel(ui);
        // Depois da lista: Esc dentro da busca já foi gasto por ela.
        if !self.app.modal_open()
            && !ctx.text_edit_focused()
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            if self.app.selecting {
                self.app.exit_selecting();
            } else if self.app.trash {
                self.app.trash = false;
                self.app.trash_selected = None;
                self.app.trash_messages = None;
            }
        }
        self.app.confirm_modal(&ctx);
        self.app.purge_modal(&ctx);
        self.app.empty_trash_modal(&ctx);
        if self.app.help {
            self.app.show_help(&ctx);
        }
    }
}
