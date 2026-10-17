//! Tela da lixeira.

use eframe::egui;
use egui::{
    Align, Button, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke, Ui,
};

use crate::modules::history::app::*;
use crate::modules::history::search::*;
use crate::modules::history::sources::{self, TrashEntry};
use crate::modules::history::ui::detail::*;
use crate::theme;

impl App {
    pub(crate) fn trash_panel(&mut self, ui: &mut Ui) {
        let mut back = false;
        let mut open = None;
        let root = sources::trash_root()
            .map(|path| path.display().to_string())
            .unwrap_or_default();

        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 16,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Lixeira")
                            .font(theme::ui(12.5))
                            .color(theme::dim()),
                    );
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(format!("{}", self.trash_entries.len()))
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Voltar")
                                        .font(theme::ui(12.0))
                                        .color(theme::faint()),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Voltar às conversas (Esc)")
                            .clicked()
                        {
                            back = true;
                        }
                        ui.add_space(12.0);
                        let empty = self.trash_entries.is_empty();
                        let esvaziar =
                            Button::new(RichText::new("Esvaziar").font(theme::ui(12.0)).color(
                                if empty {
                                    theme::faint()
                                } else {
                                    theme::danger()
                                },
                            ))
                            .frame(false);
                        if ui
                            .add_enabled(!empty, esvaziar)
                            .on_hover_text("Apagar tudo da lixeira de vez")
                            .clicked()
                        {
                            self.empty_trash = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.add(
                    Label::new(
                        RichText::new(&root)
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    )
                    .truncate(),
                )
                .on_hover_text("Snapshots recuperáveis; nada é apagado de vez sem confirmação");
            });

        let top = ui.cursor().top();
        ui.painter().hline(
            ui.max_rect().x_range(),
            top,
            Stroke::new(1.0, theme::hairline()),
        );

        if self.trash_entries.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Lixeira vazia")
                        .font(theme::display(20.0))
                        .color(theme::dim()),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("As conversas excluídas ficam aqui, com a transcrição salva.")
                        .font(theme::ui(13.0))
                        .color(theme::faint()),
                );
            });
        } else {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    for entry in &self.trash_entries {
                        let selected = self.trash_selected.as_deref() == Some(entry.path.as_path());
                        if trash_row(ui, entry, selected).clicked() {
                            open = Some(entry.path.clone());
                        }
                    }
                });
        }

        if back {
            self.trash = false;
            self.trash_selected = None;
            self.trash_messages = None;
        }
        if let Some(path) = open {
            self.trash_selected = Some(path);
            self.trash_messages = None;
        }
    }

    pub(crate) fn trash_detail(&mut self, ui: &mut Ui) {
        let entry = self
            .trash_selected
            .as_ref()
            .and_then(|path| self.trash_entries.iter().find(|entry| &entry.path == path))
            .cloned();

        let Some(entry) = entry else {
            let rect = ui.max_rect();
            let center = rect.center();
            ui.painter().text(
                egui::pos2(center.x, center.y - 18.0),
                egui::Align2::CENTER_CENTER,
                "Escolha uma conversa na lixeira",
                theme::display(24.0),
                theme::dim(),
            );
            ui.painter().text(
                egui::pos2(center.x, center.y + 16.0),
                egui::Align2::CENTER_CENTER,
                "Ela continua aqui, com a transcrição salva, até você apagar de vez.",
                theme::ui(13.5),
                theme::faint(),
            );
            return;
        };

        // Lê e converte a transcrição uma vez, ao abrir a entrada.
        if self
            .trash_messages
            .as_ref()
            .is_none_or(|(path, _)| path != &entry.path)
        {
            let text = sources::trash_transcript(&entry.path).unwrap_or_default();
            self.trash_messages = Some((entry.path.clone(), transcript_messages(&text)));
        }
        let messages = self
            .trash_messages
            .take()
            .map(|(_, messages)| messages)
            .unwrap_or_default();

        Frame::new()
            .inner_margin(Margin {
                left: 34,
                right: 34,
                top: 20,
                bottom: 18,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let purge = Button::new(
                            RichText::new("Apagar de vez")
                                .font(theme::ui(12.5))
                                .color(theme::danger()),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0, theme::hairline()))
                        .corner_radius(7)
                        .min_size(egui::vec2(0.0, 30.0));
                        if ui.add(purge).clicked() {
                            self.purge = Some(entry.path.clone());
                        }
                        ui.add_space(6.0);
                        let restore = Button::new(
                            RichText::new("↩  Restaurar")
                                .font(theme::ui(12.5))
                                .color(theme::accent()),
                        )
                        .fill(theme::accent_soft())
                        .stroke(Stroke::NONE)
                        .corner_radius(7)
                        .min_size(egui::vec2(0.0, 30.0));
                        if ui
                            .add(restore)
                            .on_hover_text(if entry.source.uses_sqlite() {
                                format!(
                                    "Devolver a conversa ao {0}. Feche o {0} antes: \
                                     ele guarda as conversas num banco SQLite que pode estar em uso.",
                                    entry.source.label()
                                )
                            } else {
                                format!("Devolver a conversa ao {}", entry.source.label())
                            })
                            .clicked()
                        {
                            self.restore_entry(&entry);
                        }
                    });
                });

                if entry.source.uses_sqlite() {
                    ui.add_space(6.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 16.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Feche o {} antes de restaurar",
                                entry.source.label()
                            ))
                            .font(theme::ui(11.5))
                            .color(theme::faint()),
                        );
                    },
                    );
                }
                ui.add_space(10.0);
                ui.add(
                    Label::new(
                        RichText::new(entry.title_or_id())
                            .font(theme::display(27.0))
                            .color(theme::text()),
                    )
                    .wrap(),
                );
                if !entry.project.is_empty() {
                    ui.add_space(4.0);
                    ui.add(
                        Label::new(
                            RichText::new(&entry.project)
                                .font(theme::mono(11.5))
                                .color(theme::faint()),
                        )
                        .truncate(),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let color = crate::modules::history::colors::source_color(entry.source);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.0, color);
                    ui.label(
                        RichText::new(entry.source.label())
                            .font(theme::ui(12.0))
                            .color(color),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("na lixeira em {}", entry.trashed_short()))
                            .font(theme::ui(12.0))
                            .color(theme::dim()),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        Label::new(
                            RichText::new(&entry.id)
                                .font(theme::mono(11.0))
                                .color(theme::faint()),
                        )
                        .truncate(),
                    );
                });
            });

        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.top(),
            Stroke::new(1.0, theme::hairline()),
        );

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let pad = 34.0;
                let max_width = 760.0;
                let extra = ((ui.available_width() - max_width - pad * 2.0) / 2.0).max(0.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(pad + extra);
                    ui.vertical(|ui| {
                        ui.set_max_width(max_width);
                        ui.add_space(18.0);
                        transcript_ui(ui, &messages, "", &mut false);
                        ui.add_space(48.0);
                    });
                });
            });

        self.trash_messages = Some((entry.path.clone(), messages));
    }
}

pub(crate) fn trash_row(ui: &mut Ui, entry: &TrashEntry, selected: bool) -> Response {
    let fill = if selected {
        theme::raised()
    } else {
        Color32::TRANSPARENT
    };

    let response = Frame::new()
        .fill(fill)
        .inner_margin(Margin {
            left: 22,
            right: 22,
            top: 13,
            bottom: 13,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                Label::new(
                    RichText::new(entry.title_or_id())
                        .font(theme::ui(15.0))
                        .color(theme::text()),
                )
                .truncate(),
            );
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
                ui.painter().circle_filled(
                    rect.center(),
                    3.0,
                    crate::modules::history::colors::source_color(entry.source),
                );
                let meta = if entry.project.is_empty() {
                    entry.source.label().to_string()
                } else {
                    format!("{} · {}", entry.source.label(), entry.project_name())
                };
                let reserve = 96.0;
                let width = (ui.available_width() - reserve).max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(meta)
                                    .font(theme::mono(12.0))
                                    .color(theme::dim()),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(Label::new(
                        RichText::new(entry.trashed_short())
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                    ));
                });
            });
        })
        .response;

    if selected {
        let rect = response.rect;
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.left_top(), egui::vec2(2.0, rect.height())),
            0,
            theme::accent(),
        );
    }

    ui.painter().hline(
        response.rect.x_range(),
        response.rect.bottom(),
        Stroke::new(1.0, theme::hairline()),
    );

    response.interact(Sense::click()).on_hover_text(format!(
        "{}\n{}",
        entry.source.label(),
        entry.id
    ))
}
