//! Lista de apps com a placa de cada um.

use eframe::egui;
use egui::{Frame, Label, Margin, RichText, Stroke, Ui};

use super::Gpu;
use crate::theme;
use crate::ui::widgets::{pill, section_title};

impl Gpu {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        if !self.loaded {
            self.refresh();
        }

        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Filtrar apps")
                            .desired_width(220.0),
                    );
                    if ui.button("Recarregar").clicked() {
                        self.refresh();
                    }
                    if let Some(message) = &self.message {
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
                });
            });

        let cards = self.cards.clone();
        let filter = self.filter.to_lowercase();
        let mut choice: Option<(String, Option<String>)> = None;
        let mut launch: Option<(super::App, Option<String>)> = None;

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
                        section_title(ui, "Placas");
                        if cards.len() < 2 {
                            ui.label(
                                RichText::new("Só uma placa de vídeo: não há o que escolher.")
                                    .font(theme::ui(12.0))
                                    .color(theme::dim()),
                            );
                        }
                        for card in &cards {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&card.name)
                                        .font(theme::ui(12.5))
                                        .color(theme::text()),
                                );
                                ui.label(
                                    RichText::new(&card.pci)
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                );
                                if card.default {
                                    pill(ui, "padrão", theme::accent(), theme::accent_soft());
                                }
                            });
                        }
                        ui.add_space(14.0);

                        section_title(ui, "Apps");
                        for app in self.apps.iter().filter(|app| {
                            filter.is_empty() || app.name.to_lowercase().contains(&filter)
                        }) {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [260.0, 20.0],
                                    Label::new(
                                        RichText::new(&app.name)
                                            .font(theme::ui(12.5))
                                            .color(theme::text()),
                                    )
                                    .truncate(),
                                );
                                let current = app
                                    .gpu
                                    .as_deref()
                                    .and_then(|pci| cards.iter().find(|c| c.pci == pci))
                                    .map_or("Padrão", |c| c.name.as_str());
                                egui::ComboBox::from_id_salt(("gpu", &app.id))
                                    .selected_text(current)
                                    .width(220.0)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(app.gpu.is_none(), "Padrão")
                                            .clicked()
                                        {
                                            choice = Some((app.id.clone(), None));
                                        }
                                        for card in &cards {
                                            let on = app.gpu.as_deref() == Some(card.pci.as_str());
                                            if ui.selectable_label(on, &card.name).clicked() {
                                                choice =
                                                    Some((app.id.clone(), Some(card.pci.clone())));
                                            }
                                        }
                                    });
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Abrir")
                                                .font(theme::ui(12.0))
                                                .color(theme::text()),
                                        )
                                        .fill(theme::raised())
                                        .stroke(Stroke::new(1.0, theme::hairline()))
                                        .corner_radius(7),
                                    )
                                    .clicked()
                                {
                                    launch = Some((app.clone(), app.gpu.clone()));
                                }
                            });
                            ui.add_space(2.0);
                        }
                    });
            });

        if let Some((id, pci)) = choice {
            self.choose(&id, pci.as_deref());
        }
        if let Some((app, pci)) = launch {
            self.launch(&app, pci.as_deref());
        }
    }
}
