//! Atualizações pendentes e contagem de pacotes.

use eframe::egui;
use egui::{Frame, Label, Margin, RichText, Stroke, Ui};

use super::{Kind, System};
use crate::format::fmt_bytes;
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
                    if ui
                        .add(action_button(ui, "Verificar de novo", false))
                        .on_hover_text("Consulta novamente se há atualizações disponíveis")
                        .clicked()
                    {
                        self.refresh();
                    }
                    ui.add_space(4.0);
                    if ui
                        .add(action_button(ui, "Atualizar pacotes", true))
                        .on_hover_text("Atualiza todos os pacotes do sistema (pede senha administrativa)\npkexec pacman -Syu")
                        .clicked()
                    {
                        self.ask(Kind::Packages);
                    }
                    if let Some(helper) = info.aur_helper {
                        ui.add_space(4.0);
                        if ui
                            .add(action_button(ui, "Atualizar AUR", false))
                            .on_hover_text(format!(
                                "Abre um terminal com {helper} -Sua: compila e instala as versões novas do AUR"
                            ))
                            .clicked()
                        {
                            self.update_aur(helper);
                        }
                    }
                    ui.add_space(4.0);
                    if ui
                        .add(action_button(ui, "Atualizar flatpak", false))
                        .on_hover_text("Atualiza todos os aplicativos Flatpak instalados\nflatpak update")
                        .clicked()
                    {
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
                            let total =
                                info.updates.len() + info.aur.len() + info.flatpaks.len();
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

                        section_title(ui, "AUR");
                        let empty = match info.aur_helper {
                            None => {
                                Some("Nenhum ajudante do AUR (paru ou yay) instalado".to_string())
                            }
                            Some(helper) if info.aur.is_empty() => {
                                Some(format!("Nenhuma atualização pendente no AUR ({helper})"))
                            }
                            Some(_) => None,
                        };
                        match empty {
                            Some(text) => {
                                ui.label(
                                    RichText::new(text)
                                        .font(theme::ui(12.0))
                                        .color(theme::dim()),
                                );
                            }
                            None => {
                                for line in &info.aur {
                                    ui.label(
                                        RichText::new(line)
                                            .font(theme::mono(11.0))
                                            .color(theme::text()),
                                    );
                                    ui.add_space(3.0);
                                }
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

                        section_title(ui, "Limpeza");
                        ui.label(
                            RichText::new(format!(
                                "cache do pacman · {}{}",
                                fmt_bytes(info.cache_bytes),
                                if info.journal_usage.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · {}", info.journal_usage)
                                }
                            ))
                            .font(theme::ui(12.0))
                            .color(theme::dim()),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    info.cache_bytes > 0,
                                    action_button(ui, "Limpar cache do pacman", true),
                                )
                                .clicked()
                            {
                                self.ask(Kind::Cache);
                            }
                            let orphans = info.orphans.clone();
                            let label = if orphans.is_empty() {
                                "Remover órfãos".to_string()
                            } else {
                                format!("Remover {} órfãos", orphans.len())
                            };
                            if ui
                                .add_enabled(!orphans.is_empty(), action_button(ui, &label, true))
                                .on_hover_text(if orphans.is_empty() {
                                    "Nenhum pacote órfão".to_string()
                                } else {
                                    orphans.join(", ")
                                })
                                .clicked()
                            {
                                self.ask(Kind::Orphans(orphans));
                            }
                            if ui
                                .add_enabled(
                                    !info.journal_usage.is_empty(),
                                    action_button(ui, "Reduzir journal", true),
                                )
                                .clicked()
                            {
                                self.ask(Kind::Journal);
                            }
                        });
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

impl System {
    pub(crate) fn logs_ui(&mut self, ui: &mut Ui) {
        let state = self
            .logs
            .lock()
            .ok()
            .map(|guard| guard.clone())
            .unwrap_or_default();

        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.add(action_button(ui, "Atualizar logs", false)).clicked() {
                        self.refresh_logs();
                    }
                    let has_entries = !state.entries.is_empty();
                    if ui
                        .add_enabled(has_entries, action_button(ui, "Copiar", false))
                        .clicked()
                    {
                        ui.ctx().copy_text(state.entries.join("\n"));
                    }
                    if ui
                        .add_enabled(has_entries, action_button(ui, "Limpar", false))
                        .on_hover_text("Esconde os erros já vistos; só os novos aparecem. O journal não é apagado.")
                        .clicked()
                    {
                        self.clear_logs();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if state.loading {
                            pill(ui, "lendo…", theme::dim(), theme::hover());
                        } else {
                            pill(
                                ui,
                                &format!("{} erros no boot", state.entries.len()),
                                if state.entries.is_empty() {
                                    theme::dim()
                                } else {
                                    theme::danger()
                                },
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
                        top: 0,
                        bottom: 22,
                    })
                    .show(ui, |ui| {
                        if let Some(error) = &state.error {
                            ui.label(
                                RichText::new(error)
                                    .font(theme::mono(11.5))
                                    .color(theme::danger()),
                            );
                            return;
                        }
                        if state.entries.is_empty() {
                            ui.label(
                                RichText::new(if self.logs_since.is_some() {
                                    "Nenhum erro novo desde a limpeza"
                                } else {
                                    "Nenhum erro do journal neste boot"
                                })
                                .font(theme::ui(12.0))
                                .color(theme::dim()),
                            );
                            return;
                        }
                        for line in &state.entries {
                            ui.label(
                                RichText::new(line)
                                    .font(theme::mono(10.5))
                                    .color(theme::dim()),
                            );
                        }
                    });
            });
    }
}

fn action_button(ui: &Ui, label: &str, danger: bool) -> egui::Button<'static> {
    let color = if danger {
        theme::danger()
    } else {
        theme::text()
    };
    egui::Button::new(RichText::new(label).font(theme::ui(12.5)).color(color))
        .fill(theme::lit(
            ui,
            if danger {
                theme::danger().gamma_multiply(0.14)
            } else {
                theme::raised()
            },
        ))
        .stroke(Stroke::new(
            1.0,
            if danger {
                theme::danger().gamma_multiply(0.5)
            } else {
                theme::hairline()
            },
        ))
        .corner_radius(8)
        .min_size(egui::vec2(0.0, 26.0))
}
