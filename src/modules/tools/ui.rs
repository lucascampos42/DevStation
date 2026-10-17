//! Versões instaladas e serviços com falha.

use eframe::egui;
use egui::{Frame, Label, Margin, RichText, Stroke, Ui};

use super::Tools;
use crate::theme;
use crate::ui::modals::confirm;
use crate::ui::widgets::{pill, section_title};

impl Tools {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(request) = self.confirm.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.confirm = None;
                    if let Some(unit) = self.pending.take() {
                        self.run_restart(unit);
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
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Verificar de novo")
                                    .font(theme::ui(12.5))
                                    .color(theme::text()),
                            )
                            .fill(theme::raised())
                            .stroke(Stroke::new(1.0, theme::hairline()))
                            .corner_radius(8)
                            .min_size(egui::vec2(0.0, 26.0)),
                        )
                        .clicked()
                    {
                        self.refresh();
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
                            pill(ui, "lendo…", theme::dim(), theme::hover());
                        } else {
                            pill(
                                ui,
                                &format!("{} instaladas", info.tools.len()),
                                theme::accent(),
                                theme::accent_soft(),
                            );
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
                        if let Some(error) = &info.error {
                            ui.label(
                                RichText::new(format!("systemctl: {error}"))
                                    .font(theme::mono(11.5))
                                    .color(theme::danger()),
                            );
                            ui.add_space(10.0);
                        }

                        section_title(ui, "Serviços com falha");
                        if info.failed.is_empty() {
                            ui.label(
                                RichText::new("Nenhuma unidade systemd falhou")
                                    .font(theme::ui(12.0))
                                    .color(theme::dim()),
                            );
                        } else {
                            for unit in &info.failed {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        Label::new(
                                            RichText::new(unit)
                                                .font(theme::mono(11.5))
                                                .color(theme::text()),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Reiniciar")
                                                            .font(theme::ui(12.0))
                                                            .color(theme::text()),
                                                    )
                                                    .fill(theme::raised())
                                                    .stroke(Stroke::new(1.0, theme::hairline()))
                                                    .corner_radius(7)
                                                    .min_size(egui::vec2(0.0, 24.0)),
                                                )
                                                .clicked()
                                            {
                                                self.restart(unit);
                                            }
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                            }
                        }
                        ui.add_space(18.0);

                        section_title(ui, "Ferramentas instaladas");
                        if info.tools.is_empty() && !info.loading {
                            ui.label(
                                RichText::new("Nenhuma ferramenta conhecida no PATH")
                                    .font(theme::ui(12.0))
                                    .color(theme::faint()),
                            );
                        }
                        for tool in &info.tools {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [96.0, 18.0],
                                    Label::new(
                                        RichText::new(&tool.name)
                                            .font(theme::ui(12.5))
                                            .color(theme::text()),
                                    ),
                                );
                                ui.add(
                                    Label::new(
                                        RichText::new(&tool.version)
                                            .font(theme::mono(11.0))
                                            .color(theme::faint()),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.add_space(3.0);
                        }
                    });
            });
    }
}
