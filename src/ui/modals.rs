//! Janelas modais compartilhadas pelos módulos.

use eframe::egui;
use egui::{Button, Color32, Frame, Margin, RichText, Stroke};

use crate::theme;

#[derive(Clone)]
pub(crate) struct ConfirmRequest {
    pub heading: String,
    pub body: String,
    pub action: String,
    pub danger: bool,
}

/// Mostra o modal e devolve a decisão quando o usuário responde.
pub(crate) fn confirm(ctx: &egui::Context, request: &ConfirmRequest) -> Option<bool> {
    let mut decision: Option<bool> = None;
    egui::Modal::new(egui::Id::unique(("confirm", &request.heading)))
        .frame(
            Frame::new()
                .fill(theme::raised())
                .stroke(Stroke::new(1.0, theme::hairline()))
                .corner_radius(14)
                .inner_margin(Margin::same(24)),
        )
        .show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                RichText::new(&request.heading)
                    .font(theme::display(22.0))
                    .color(theme::text()),
            );
            ui.add_space(10.0);
            ui.label(
                RichText::new(&request.body)
                    .font(theme::ui(13.0))
                    .color(theme::dim()),
            );
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        Button::new(
                            RichText::new("Cancelar")
                                .font(theme::ui(13.5))
                                .color(theme::dim()),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0, theme::hairline()))
                        .corner_radius(7),
                    )
                    .clicked()
                {
                    decision = Some(false);
                }
                let color = if request.danger {
                    theme::danger()
                } else {
                    theme::accent()
                };
                if ui
                    .add(
                        Button::new(
                            RichText::new(&request.action)
                                .font(theme::ui(13.5))
                                .color(theme::bg()),
                        )
                        .fill(color)
                        .stroke(Stroke::NONE)
                        .corner_radius(7),
                    )
                    .clicked()
                {
                    decision = Some(true);
                }
            });

            if decision.is_none() {
                let keys = ctx.input(|i| {
                    (
                        i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space),
                        i.key_pressed(egui::Key::Escape),
                    )
                });
                if keys.0 {
                    decision = Some(true);
                } else if keys.1 {
                    decision = Some(false);
                }
            }
        });
    decision
}
