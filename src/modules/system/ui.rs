//! Atualizações pendentes e contagem de pacotes.

use eframe::egui;
use egui::{Frame, Label, Margin, RichText, Stroke, Ui};

use super::{Kind, System};
use crate::theme;
use crate::ui::modals::confirm;
use crate::ui::widgets::{pill, section_title};

impl System {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(request) = self.confirm.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.confirm = None;
                    if let Some(kind) = self.pending.take() {
                        self.run_update(kind);
                    }
                }
                Some(false) => {
                    self.confirm = None;
                    self.pending = None;
                }
                None => {}
            }
        }

        let info = self
            .info
            .lock()
            .ok()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let message = self.message.lock().ok().and_then(|guard| guard.clone());

        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if action_button(ui, "Verificar de novo", false).clicked() {
                        self.refresh();
                    }
                    ui.add_space(4.0);
                    if action_button(ui, "Atualizar pacotes", true)
                        .on_hover_text("Executa pacman -Syu com pkexec")
                        .clicked()
                    {
                        self.ask(Kind::Packages);
                    }
                    ui.add_space(4.0);
                    if action_button(ui, "Atualizar flatpak", false).clicked() {
                        self.ask(Kind::Flatpak);
                    }
                    if let Some(message) = &message {
                        ui.add_space(10.0);
                        ui.add(
                            Label::new(
                                RichText::new(message)
                                    .font(theme::mono(11.0))
                                    .color(theme::dim()),
                            )
                            .truncate(),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if info.loading {
                            pill(ui, "verificando…", theme::dim(), theme::hover());
                        } else {
                            let total = info.updates.len() + info.flatpaks.len();
                            let (label, color) = if total == 0 {
                                ("tudo em dia".to_string(), theme::dim())
                            } else {
                                (format!("{total} atualizações"), theme::accent())
                            };
                            pill(ui, &label, color, theme::accent_soft());
                        }
                    });
                });
            });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 6,
                        bottom: 22,
                    })
                    .show(ui, |ui| {
                        if let Some(error) = &info.error
                            && !error.is_empty()
                        {
                            ui.label(
                                RichText::new(error)
                                    .font(theme::mono(11.5))
                                    .color(theme::danger()),
                            );
                            ui.add_space(12.0);
                        }

                        section_title(ui, "Pacotes do sistema");
                        if info.updates.is_empty() {
                            ui.label(
                                RichText::new("Nenhuma atualização pendente no pacman")
                                    .font(theme::ui(12.0))
                                    .color(theme::dim()),
                            );
                        } else {
                            for line in &info.updates {
                                ui.label(
                                    RichText::new(line)
                                        .font(theme::mono(11.0))
                                        .color(theme::text()),
                                );
                                ui.add_space(3.0);
                            }
                        }
                        ui.add_space(18.0);

                        section_title(ui, "Flatpak");
                        if info.flatpaks.is_empty() {
                            ui.label(
                                RichText::new("Nenhuma atualização pendente no flatpak")
                                    .font(theme::ui(12.0))
                                    .color(theme::dim()),
                            );
                        } else {
                            for line in &info.flatpaks {
                                ui.label(
                                    RichText::new(line)
                                        .font(theme::mono(11.0))
                                        .color(theme::text()),
                                );
                                ui.add_space(3.0);
                            }
                        }
                        ui.add_space(18.0);

                        section_title(ui, "Instalados");
                        ui.label(
                            RichText::new(format!(
                                "{} pacotes no pacman · {} aplicativos flatpak",
                                info.packages, info.flatpak_count
                            ))
                            .font(theme::ui(12.0))
                            .color(theme::dim()),
                        );
                    });
            });
    }
}

fn action_button(ui: &mut Ui, label: &str, danger: bool) -> egui::Response {
    let color = if danger {
        theme::danger()
    } else {
        theme::text()
    };
    ui.add(
        egui::Button::new(RichText::new(label).font(theme::ui(12.5)).color(color))
            .fill(if danger {
                theme::danger().gamma_multiply(0.14)
            } else {
                theme::raised()
            })
            .stroke(Stroke::new(
                1.0,
                if danger {
                    theme::danger().gamma_multiply(0.5)
                } else {
                    theme::hairline()
                },
            ))
            .corner_radius(8)
            .min_size(egui::vec2(0.0, 26.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}
