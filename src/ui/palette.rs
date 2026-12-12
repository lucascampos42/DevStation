//! Busca global (Ctrl+K): salta para módulo, repositório, container ou conversa.

use eframe::egui;
use egui::{Align, Frame, Key, Layout, Margin, RichText, Stroke, StrokeKind, TextEdit};

use crate::app::Module;
use crate::theme;
use crate::ui::widgets::{kbd_chip, specular_top};

#[derive(Clone)]
pub(crate) enum Action {
    Module(Module),
    Repo(std::path::PathBuf),
    Container(String),
    Session(String),
    /// Trecho de código encontrado pelo `rg`, com arquivo e linha.
    Code {
        file: String,
        line: u32,
    },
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
    let sel_id = egui::Id::unique("palette-selected-idx");
    let prev_query_id = egui::Id::unique("palette-prev-query");
    let mut selected = ctx.data(|d| d.get_temp::<usize>(sel_id)).unwrap_or(0);
    let prev_query = ctx
        .data(|d| d.get_temp::<String>(prev_query_id))
        .unwrap_or_default();
    if focus || prev_query != *query {
        selected = 0;
        ctx.data_mut(|d| d.insert_temp(prev_query_id, query.clone()));
    }

    let modal = egui::Modal::new(egui::Id::unique("global-palette"))
        .frame(
            Frame::new()
                .fill(theme::raised())
                .stroke(Stroke::new(1.0, theme::hairline()))
                .corner_radius(14)
                .shadow(theme::shadow_float())
                .inner_margin(Margin::same(14)),
        )
        .show(ctx, |ui| {
            specular_top(ui.painter(), ui.max_rect().expand(14.0), 14.0);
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

            if !matches.is_empty() {
                if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                    selected = (selected + 1) % matches.len();
                } else if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                    selected = if selected == 0 {
                        matches.len() - 1
                    } else {
                        selected - 1
                    };
                }
                selected = selected.min(matches.len() - 1);
            } else {
                selected = 0;
            }
            ctx.data_mut(|d| d.insert_temp(sel_id, selected));

            if matches.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Nada encontrado")
                        .font(theme::ui(12.5))
                        .color(theme::faint()),
                );
                ui.add_space(6.0);
            }

            for (idx, item) in matches.iter().enumerate() {
                let is_selected = idx == selected;
                let response = Frame::new()
                    .fill(if is_selected {
                        theme::accent_soft()
                    } else {
                        egui::Color32::TRANSPARENT
                    })
                    .stroke(if is_selected {
                        Stroke::new(1.0, theme::accent().gamma_multiply(0.35))
                    } else {
                        Stroke::NONE
                    })
                    .corner_radius(8)
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&item.label).font(theme::ui(13.0)).color(
                                if is_selected {
                                    theme::accent()
                                } else {
                                    theme::text()
                                },
                            ));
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
                if response.hovered() {
                    ctx.data_mut(|d| d.insert_temp(sel_id, idx));
                    if !is_selected {
                        ui.painter().rect_stroke(
                            response.rect,
                            8.0,
                            Stroke::new(1.0, theme::hairline()),
                            StrokeKind::Inside,
                        );
                    }
                }
                if response.clicked() {
                    chosen = Some(item.action.clone());
                }
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                kbd_chip(ui, "↑↓");
                ui.label(
                    RichText::new("navegar")
                        .font(theme::ui(11.0))
                        .color(theme::faint()),
                );
                ui.add_space(6.0);
                kbd_chip(ui, "Enter");
                ui.label(
                    RichText::new("abrir")
                        .font(theme::ui(11.0))
                        .color(theme::faint()),
                );
                ui.add_space(6.0);
                kbd_chip(ui, "Esc");
                ui.label(
                    RichText::new("fechar")
                        .font(theme::ui(11.0))
                        .color(theme::faint()),
                );
            });

            if chosen.is_none() && ui.input(|i| i.key_pressed(Key::Enter)) {
                chosen = matches.get(selected).map(|item| item.action.clone());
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
