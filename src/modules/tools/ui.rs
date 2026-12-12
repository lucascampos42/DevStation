//! Versões instaladas e serviços com falha.

use eframe::egui;
use egui::{Frame, Label, Margin, RichText, Ui};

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
                    if let Some((unit, verb)) = self.pending.take() {
                        self.run_act(unit, verb);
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
                            let failed: Vec<(String, String)> = info
                                .failed
                                .iter()
                                .map(|unit| (unit.name.clone(), unit.description.clone()))
                                .collect();
                            let mut act: Option<(String, String)> = None;
                            for (unit, description) in &failed {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.add(
                                            Label::new(
                                                RichText::new(unit)
                                                    .font(theme::mono(11.5))
                                                    .color(theme::text()),
                                            )
                                            .truncate(),
                                        );
                                        if !description.is_empty() {
                                            ui.add(
                                                Label::new(
                                                    RichText::new(description)
                                                        .font(theme::ui(11.0))
                                                        .color(theme::faint()),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Parar")
                                                            .font(theme::ui(12.0))
                                                            .color(theme::danger()),
                                                    )
                                                    .corner_radius(7)
                                                    .min_size(egui::vec2(0.0, 24.0)),
                                                )
                                                .clicked()
                                            {
                                                act = Some((unit.clone(), "stop".to_string()));
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Reiniciar")
                                                            .font(theme::ui(12.0))
                                                            .color(theme::text()),
                                                    )
                                                    .corner_radius(7)
                                                    .min_size(egui::vec2(0.0, 24.0)),
                                                )
                                                .clicked()
                                            {
                                                act = Some((unit.clone(), "restart".to_string()));
                                            }
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                            }
                            if let Some((unit, verb)) = act {
                                self.act(&unit, &verb);
                            }
                        }
                        ui.add_space(18.0);

                        section_title(ui, "Timers");
                        if info.timers.is_empty() {
                            ui.label(
                                RichText::new("Nenhum timer systemd agendado")
                                    .font(theme::ui(12.0))
                                    .color(theme::dim()),
                            );
                        } else {
                            let mut act: Option<String> = None;
                            for timer in info.timers.iter().take(20) {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.add(
                                            Label::new(
                                                RichText::new(&timer.name)
                                                    .font(theme::mono(11.5))
                                                    .color(theme::text()),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            Label::new(
                                                RichText::new(format!(
                                                    "próxima: {} · {}",
                                                    if timer.next.is_empty() {
                                                        "—"
                                                    } else {
                                                        &timer.next
                                                    },
                                                    if timer.activates.is_empty() {
                                                        "—"
                                                    } else {
                                                        &timer.activates
                                                    }
                                                ))
                                                .font(theme::mono(10.5))
                                                .color(theme::faint()),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Iniciar agora")
                                                            .font(theme::ui(12.0))
                                                            .color(theme::text()),
                                                    )
                                                    .corner_radius(7)
                                                    .min_size(egui::vec2(0.0, 24.0)),
                                                )
                                                .on_hover_text(
                                                    "Roda o serviço do timer agora, sem esperar o horário",
                                                )
                                                .clicked()
                                            {
                                                act = Some(timer.name.clone());
                                            }
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                            }
                            if let Some(unit) = act {
                                self.act(&unit, "start");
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
