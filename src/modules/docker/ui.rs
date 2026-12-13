//! Telas do Docker: lista à esquerda, detalhe e logs à direita.

use eframe::egui;
use egui::{Align, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke, Ui};

use super::{Action, Container, Docker, Image, Lists, Tab, Volume};
use crate::format::fmt_bytes;
use crate::theme;
use crate::ui::modals::confirm;
use crate::ui::widgets::{pill, section_title, tabs};

impl Docker {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(request) = self.confirm.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.confirm = None;
                    if let Some(action) = self.pending.take() {
                        self.run_action(action);
                    }
                }
                Some(false) => {
                    self.confirm = None;
                    self.pending = None;
                }
                None => {}
            }
        }

        let lists = self
            .lists
            .lock()
            .ok()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let logs = self.logs.lock().ok().and_then(|guard| guard.clone());
        let action = self.action_message();

        let mut tab = self.tab.index();
        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    tabs(ui, &["Containers", "Imagens", "Volumes"], &mut tab);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(message) = &action {
                            ui.add(
                                Label::new(
                                    RichText::new(message)
                                        .font(theme::mono(11.0))
                                        .color(theme::dim()),
                                )
                                .truncate(),
                            );
                        }
                        let prune = match Tab::from_index(tab) {
                            Tab::Containers => None,
                            Tab::Images => Some((
                                Action::PruneImages,
                                "Remove imagens sem tag e sem container",
                            )),
                            Tab::Volumes => Some((
                                Action::PruneVolumes,
                                "Remove volumes anônimos sem nenhum container usando",
                            )),
                        };
                        if let Some((action, hint)) = prune
                            && plain_button(ui, "Limpar sem uso")
                                .on_hover_text(hint)
                                .clicked()
                        {
                            self.ask(action, "");
                        }
                    });
                });
            });
        self.tab = Tab::from_index(tab);

        if let Some(error) = &lists.error {
            Frame::new()
                .inner_margin(Margin {
                    left: 22,
                    right: 22,
                    top: 8,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Docker indisponível: {error}"))
                            .font(theme::mono(11.5))
                            .color(theme::danger()),
                    );
                });
        }

        egui::Panel::left("docker-list")
            .resizable(true)
            .default_size(400.0)
            .min_size(330.0)
            .max_size(620.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: 14,
                                right: 14,
                                top: 10,
                                bottom: 12,
                            })
                            .show(ui, |ui| match self.tab {
                                Tab::Containers => {
                                    for container in &lists.containers {
                                        let selected =
                                            self.selected.as_deref() == Some(container.id.as_str());
                                        if container_row(ui, container, selected).clicked() {
                                            self.select(&container.id);
                                        }
                                        ui.add_space(2.0);
                                    }
                                    if lists.containers.is_empty() {
                                        empty_list(ui, "Nenhum container");
                                    }
                                }
                                Tab::Images => {
                                    for image in &lists.images {
                                        let reference = image.reference();
                                        let selected =
                                            self.selected.as_deref() == Some(reference.as_str());
                                        if image_row(ui, image, selected).clicked() {
                                            self.selected = Some(reference);
                                        }
                                        ui.add_space(2.0);
                                    }
                                    if lists.images.is_empty() {
                                        empty_list(ui, "Nenhuma imagem");
                                    }
                                }
                                Tab::Volumes => {
                                    for volume in &lists.volumes {
                                        let selected =
                                            self.selected.as_deref() == Some(volume.name.as_str());
                                        if volume_row(ui, volume, selected).clicked() {
                                            self.selected = Some(volume.name.clone());
                                        }
                                        ui.add_space(2.0);
                                    }
                                    if lists.volumes.is_empty() {
                                        empty_list(ui, "Nenhum volume");
                                    }
                                }
                            });
                    });
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 28,
                        right: 28,
                        top: 16,
                        bottom: 20,
                    })
                    .show(ui, |ui| match self.tab {
                        Tab::Containers => self.container_detail(ui, &lists, logs.as_ref()),
                        Tab::Images => self.image_detail(ui, &lists),
                        Tab::Volumes => self.volume_detail(ui, &lists),
                    });
            });
    }

    fn container_detail(&mut self, ui: &mut Ui, lists: &Lists, logs: Option<&(String, String)>) {
        let Some(container) = self
            .selected
            .as_ref()
            .and_then(|id| lists.containers.iter().find(|c| &c.id == id))
            .cloned()
        else {
            empty_detail(
                ui,
                "Nenhum container selecionado",
                "Escolha um container na lista para ver os detalhes e os logs.",
            );
            return;
        };

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&container.name)
                    .font(theme::display(21.0))
                    .color(theme::text()),
            );
            ui.add_space(8.0);
            pill(
                ui,
                &container.state,
                state_color(&container.state),
                theme::accent_soft(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Remover", true).clicked() {
                    self.ask(
                        Action::RemoveContainer(container.id.clone()),
                        &container.name,
                    );
                }
                ui.add_space(4.0);
                if button(ui, "Reiniciar", false).clicked() {
                    self.ask(Action::Restart(container.id.clone()), &container.name);
                }
                ui.add_space(4.0);
                if container.running() {
                    if button(ui, "Shell", false)
                        .on_hover_text("Abre um terminal dentro do container (docker exec -it)")
                        .clicked()
                    {
                        self.open_shell(&container.id);
                    }
                    ui.add_space(4.0);
                    if button(ui, "Parar", false).clicked() {
                        self.ask(Action::Stop(container.id.clone()), &container.name);
                    }
                } else if button(ui, "Iniciar", false).clicked() {
                    self.ask(Action::Start(container.id.clone()), &container.name);
                }
            });
        });
        ui.add_space(10.0);

        meta(ui, "imagem", &container.image);
        meta(ui, "status", &container.status);
        if !container.ports.is_empty() {
            meta(ui, "portas", &container.ports);
        }
        if let (Some(cpu), Some(used)) = (container.cpu, container.mem_used) {
            let limit = container
                .mem_limit
                .map_or_else(String::new, |limit| format!(" / {}", fmt_bytes(limit)));
            meta(
                ui,
                "consumo",
                &format!("CPU {cpu:.1}% · {} memória{limit}", fmt_bytes(used)),
            );
        }
        meta(ui, "id", &container.id);
        ui.add_space(16.0);

        section_title(ui, "Logs (últimas 300 linhas)");
        let text = match logs {
            Some((id, text)) if id == &container.id => text.clone(),
            _ => "Carregando…".to_string(),
        };
        Frame::new()
            .fill(theme::raised())
            .stroke(Stroke::new(1.0, theme::hairline()))
            .corner_radius(10)
            .inner_margin(Margin::same(12))
            .shadow(theme::shadow_card())
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .stick_to_bottom(true)
                    .max_height((ui.available_height() - 12.0).max(140.0))
                    .show(ui, |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(text)
                                    .font(theme::mono(11.0))
                                    .color(theme::dim()),
                            )
                            .selectable(true)
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
            });
    }

    fn image_detail(&mut self, ui: &mut Ui, lists: &Lists) {
        let Some(image) = self
            .selected
            .as_ref()
            .and_then(|name| lists.images.iter().find(|i| &i.reference() == name))
            .cloned()
        else {
            empty_detail(
                ui,
                "Nenhuma imagem selecionada",
                "Escolha uma imagem na lista.",
            );
            return;
        };
        let title = format!("{}:{}", image.repository, image.tag);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&title)
                    .font(theme::display(21.0))
                    .color(theme::text()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Remover", true).clicked() {
                    self.ask(Action::RemoveImage(image.reference()), &title);
                }
            });
        });
        ui.add_space(12.0);
        meta(ui, "id", &image.id);
        meta(ui, "tamanho", &image.size);
        meta(ui, "criada", &image.created);
    }

    fn volume_detail(&mut self, ui: &mut Ui, lists: &Lists) {
        let Some(volume) = self
            .selected
            .as_ref()
            .and_then(|name| lists.volumes.iter().find(|v| &v.name == name))
            .cloned()
        else {
            empty_detail(
                ui,
                "Nenhum volume selecionado",
                "Escolha um volume na lista.",
            );
            return;
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&volume.name)
                    .font(theme::display(21.0))
                    .color(theme::text()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Remover", true).clicked() {
                    self.ask(Action::RemoveVolume(volume.name.clone()), &volume.name);
                }
            });
        });
        ui.add_space(12.0);
        meta(ui, "driver", &volume.driver);
        meta(ui, "montado em", &volume.mountpoint);
    }
}

fn plain_button(ui: &mut Ui, label: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::ui(12.5))
                .color(theme::dim()),
        )
        .corner_radius(7)
        .min_size(egui::vec2(0.0, 26.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn button(ui: &mut Ui, label: &str, danger: bool) -> Response {
    let color = if danger {
        theme::danger()
    } else {
        theme::text()
    };
    ui.add(
        egui::Button::new(RichText::new(label).font(theme::ui(13.0)).color(color))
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
            .min_size(egui::vec2(0.0, 30.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn meta(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [92.0, 18.0],
            Label::new(
                RichText::new(label)
                    .font(theme::ui(12.0))
                    .color(theme::faint()),
            ),
        );
        ui.add(Label::new(
            RichText::new(value)
                .font(theme::mono(11.5))
                .color(theme::dim()),
        ));
    });
    ui.add_space(3.0);
}

fn state_color(state: &str) -> Color32 {
    match state {
        "running" => theme::accent(),
        "paused" | "restarting" => theme::dim(),
        "dead" => theme::danger(),
        _ => theme::faint(),
    }
}

fn container_row(ui: &mut Ui, container: &Container, selected: bool) -> Response {
    let right = match (container.cpu, container.mem_used) {
        (Some(cpu), Some(mem)) => format!("{cpu:.1}% · {}", fmt_bytes(mem)),
        _ => container.state.clone(),
    };
    row(
        ui,
        selected,
        &container.name,
        &format!("{} · {}", container.image, container.status),
        &right,
        state_color(&container.state),
    )
}

fn image_row(ui: &mut Ui, image: &Image, selected: bool) -> Response {
    row(
        ui,
        selected,
        &format!("{}:{}", image.repository, image.tag),
        &image.id,
        &image.size,
        theme::faint(),
    )
}

fn volume_row(ui: &mut Ui, volume: &Volume, selected: bool) -> Response {
    row(
        ui,
        selected,
        &volume.name,
        &volume.driver,
        "",
        theme::faint(),
    )
}

fn row(
    ui: &mut Ui,
    selected: bool,
    title: &str,
    subtitle: &str,
    right: &str,
    dot: Color32,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 54.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected {
        ui.painter().rect_filled(rect, 8.0, theme::hover());
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, theme::hover().gamma_multiply(0.55));
    }
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 3.5, dot);
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.top() + 9.0),
        egui::Align2::LEFT_TOP,
        elide(title, 44),
        theme::ui(13.0),
        theme::text(),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.bottom() - 20.0),
        egui::Align2::LEFT_TOP,
        elide(subtitle, 46),
        theme::mono(10.5),
        theme::faint(),
    );
    if !right.is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            right,
            theme::mono(10.5),
            theme::dim(),
        );
    }
    response
}

fn elide(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn empty_list(ui: &mut Ui, text: &str) {
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(text)
                .font(theme::ui(12.5))
                .color(theme::faint()),
        );
    });
}

fn empty_detail(ui: &mut Ui, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.label(
            RichText::new(title)
                .font(theme::display(19.0))
                .color(theme::dim()),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(hint)
                .font(theme::ui(12.5))
                .color(theme::faint()),
        );
    });
}
