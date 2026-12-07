//! Busca global (Ctrl+K): salta para módulo, repositório, container ou conversa.

use eframe::egui;
use egui::{Align, Frame, Key, Layout, Margin, RichText, Stroke, TextEdit};

use crate::app::Module;
use crate::theme;

#[derive(Clone)]
pub(crate) enum Action {
    Module(Module),
    Repo(std::path::PathBuf),
    Container(String),
    Session(String),
}

pub(crate) struct Item {
    pub(crate) label: String,
    pub(crate) detail: String,
    pub(crate) action: Action,
}

/// Desenha o painel de busca. Devolve a ação escolhida; fecha ao escolher ou
/// com Esc.
pub(crate) fn show(
    ctx: &egui::Context,
    open: &mut bool,
    query: &mut String,
    items: &[Item],
    focus: bool,
) -> Option<Action> {
    let mut chosen: Option<Action> = None;
    let modal = egui::Modal::new(egui::Id::unique("global-palette"))
        .frame(
            Frame::new()
                .fill(theme::raised())
                .stroke(Stroke::new(1.0, theme::hairline()))
                .corner_radius(14)
                .inner_margin(Margin::same(14)),
        )
        .show(ctx, |ui| {
            ui.set_width(560.0);
            let field = ui.add(
                TextEdit::singleline(query)
                    .hint_text("Módulo, repositório, container ou conversa…")
                    .font(theme::ui(14.5))
                    .desired_width(f32::INFINITY),
            );
            if focus {
                field.request_focus();
            }
            ui.add_space(8.0);

            let needle = query.trim().to_lowercase();
            let matches: Vec<&Item> = items
                .iter()
                .filter(|item| {
                    needle.is_empty()
                        || item.label.to_lowercase().contains(&needle)
                        || item.detail.to_lowercase().contains(&needle)
                })
                .take(9)
                .collect();

            if matches.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Nada encontrado")
                        .font(theme::ui(12.5))
                        .color(theme::faint()),
                );
                ui.add_space(6.0);
            }

            for item in &matches {
                let response = Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .corner_radius(8)
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&item.label)
                                    .font(theme::ui(13.0))
                                    .color(theme::text()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(&item.detail)
                                        .font(theme::mono(10.5))
                                        .color(theme::faint()),
                                );
                            });
                        });
                    })
                    .response
                    .interact(egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    chosen = Some(item.action.clone());
                }
            }

            if chosen.is_none() && ui.input(|i| i.key_pressed(Key::Enter)) {
                chosen = matches.first().map(|item| item.action.clone());
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                *open = false;
            }
        });
    if modal.backdrop_response.clicked() {
        *open = false;
    }

    if chosen.is_some() {
        *open = false;
        query.clear();
    }
    chosen
}
