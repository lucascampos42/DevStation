//! Painel da lista: busca, filtros e linhas das conversas.

use eframe::egui;
use egui::{
    Align, Button, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke,
    StrokeKind, Ui,
};

use crate::modules::history::app::*;
use crate::modules::history::model::{self, Session};
use crate::modules::history::ui::widgets::*;
use crate::theme;

/// Altura de uma linha de conversa, margens incluídas. A virtualização usa
/// este valor para pular linhas fora da tela.
const ROW_HEIGHT: f32 = 56.0;
const ROW_CONTENT_HEIGHT: f32 = 42.0;

impl App {
    /// Busca com lupa, botão de limpar, `Ctrl+F` para focar e `Esc` para limpar.
    pub(crate) fn search_field(&mut self, ui: &mut Ui) {
        let id = egui::Id::unique("search");
        let focused = ui.memory(|m| m.has_focus(id));
        let stroke = if focused {
            Stroke::new(1.5, theme::accent())
        } else {
            Stroke::new(1.0, theme::hairline())
        };
        Frame::new()
            .fill(theme::bg())
            .stroke(stroke)
            .corner_radius(11)
            .inner_margin(Margin {
                left: 10,
                right: 8,
                top: 6,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    let (icon, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
                    let color = if focused {
                        theme::accent()
                    } else {
                        theme::faint()
                    };
                    let center = icon.center() - egui::vec2(1.0, 1.0);
                    ui.painter()
                        .circle_stroke(center, 5.0, Stroke::new(1.6, color));
                    ui.painter().line_segment(
                        [center + egui::vec2(3.7, 3.7), center + egui::vec2(7.0, 7.0)],
                        Stroke::new(1.8, color),
                    );
                    ui.add_space(4.0);

                    let has_text = !self.filter.is_empty();
                    let right = if has_text { 26.0 } else { 52.0 };
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .id(id)
                            .hint_text(
                                RichText::new("Buscar no título, no projeto e na conversa")
                                    .color(theme::faint()),
                            )
                            .font(theme::ui(14.0))
                            .text_color(theme::text())
                            .desired_width((ui.available_width() - right).max(60.0))
                            .frame(Frame::NONE)
                            .margin(Margin::ZERO)
                            .min_size(egui::vec2(0.0, 22.0))
                            .align(egui::Align2::LEFT_CENTER),
                    );
                    // O egui tira o foco no Esc antes de desenhar o campo.
                    if edit.lost_focus()
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                    {
                        self.filter.clear();
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if has_text {
                            let clear = ui
                                .add(
                                    Button::new(
                                        RichText::new("✕")
                                            .font(theme::ui(12.0))
                                            .color(theme::dim()),
                                    )
                                    .corner_radius(99)
                                    .min_size(egui::vec2(20.0, 20.0)),
                                )
                                .on_hover_text("Limpar busca (Esc)");
                            if clear.clicked() {
                                self.filter.clear();
                                ui.memory_mut(|m| m.request_focus(id));
                            }
                        } else if !focused {
                            let galley = ui.painter().layout_no_wrap(
                                format!("{CMD_KEY} F"),
                                theme::mono(10.5),
                                theme::faint(),
                            );
                            let size = galley.size() + egui::vec2(10.0, 4.0);
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().rect_stroke(
                                rect,
                                5.0,
                                Stroke::new(1.0, theme::hairline()),
                                StrokeKind::Inside,
                            );
                            ui.painter().galley(
                                rect.center() - galley.size() / 2.0,
                                galley,
                                theme::faint(),
                            );
                        }
                    });
                });
            });

        let shortcut = !self.modal_open()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
        if shortcut {
            ui.memory_mut(|m| m.request_focus(id));
        }
    }

    pub(crate) fn list_panel(&mut self, ui: &mut Ui) {
        let mut select_now: Option<usize> = None;
        let mut hover_now: Option<String> = None;
        let mut toggle_now: Option<String> = None;
        let mut trash_now: Option<String> = None;

        let panel = egui::Panel::left("list")
            .resizable(true)
            .default_size(self.saved.list_width.unwrap_or(440.0).max(400.0))
            .min_size(400.0)
            .max_size(640.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                if self.view == View::Essentials {
                    self.essentials_panel(ui);
                    return;
                }
                if self.trash {
                    self.trash_panel(ui);
                    return;
                }

                Frame::new()
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 16,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        self.search_field(ui);
                        ui.add_space(10.0);
                        self.filter_bar(ui);

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Conversas")
                                    .font(theme::ui(12.5))
                                    .color(theme::dim()),
                            );
                            ui.add_space(5.0);
                            ui.label(
                                RichText::new(format!("{}", self.visible.len()))
                                    .font(theme::mono(11.0))
                                    .color(theme::faint()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = if self.selecting {
                                    "Cancelar"
                                } else {
                                    "Selecionar"
                                };
                                let color = if self.selecting {
                                    theme::accent()
                                } else {
                                    theme::faint()
                                };
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new(label).font(theme::ui(12.0)).color(color),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Excluir várias conversas de uma vez")
                                    .clicked()
                                {
                                    if self.selecting {
                                        self.exit_selecting();
                                    } else {
                                        self.selecting = true;
                                    }
                                }
                                ui.add_space(12.0);
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Lixeira")
                                                .font(theme::ui(12.0))
                                                .color(theme::faint()),
                                        )
                                        .frame(false),
                                    )
                                    .on_hover_text("Conversas movidas para a lixeira")
                                    .clicked()
                                {
                                    self.trash = true;
                                    self.selecting = false;
                                    self.load_trash();
                                }
                            });
                        });

                        if self.selecting {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{} selecionada(s)", self.checked.len()))
                                        .font(theme::ui(12.0))
                                        .color(if self.checked.is_empty() {
                                            theme::faint()
                                        } else {
                                            theme::accent()
                                        }),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let can_delete = !self.checked.is_empty();
                                    let delete = Button::new(
                                        RichText::new("Excluir").font(theme::ui(12.0)).color(
                                            if can_delete {
                                                theme::danger()
                                            } else {
                                                theme::faint()
                                            },
                                        ),
                                    )
                                    .frame(false);
                                    if ui.add_enabled(can_delete, delete).clicked() {
                                        self.confirm = Some(Confirm::Many(
                                            self.checked.iter().cloned().collect(),
                                        ));
                                    }
                                    ui.add_space(2.0);
                                    if ui
                                        .add(
                                            Button::new(
                                                RichText::new("Todas")
                                                    .font(theme::ui(12.0))
                                                    .color(theme::faint()),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_text("Selecionar as conversas visíveis")
                                        .clicked()
                                    {
                                        self.check_all_visible();
                                    }
                                    ui.add_space(2.0);
                                    if ui
                                        .add_enabled(
                                            !self.checked.is_empty(),
                                            Button::new(
                                                RichText::new("Limpar")
                                                    .font(theme::ui(12.0))
                                                    .color(theme::faint()),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        self.checked.clear();
                                    }
                                });
                            });
                        }
                    });

                let top = ui.cursor().top();
                ui.painter().hline(
                    ui.max_rect().x_range(),
                    top,
                    Stroke::new(1.0, theme::hairline()),
                );

                if self.visible.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Nada encontrado")
                                .font(theme::display(20.0))
                                .color(theme::dim()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Ajuste a busca, o app ou o projeto.")
                                .font(theme::ui(13.0))
                                .color(theme::faint()),
                        );
                    });
                    return;
                }

                let visible = std::mem::take(&mut self.visible);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let now = chrono::Local::now();
                        let clip = ui.clip_rect();
                        let mut group = String::new();
                        let mut measured: Option<f32> = None;
                        let mut first = true;
                        for &index in &visible {
                            let session = &self.sessions[index];
                            let label = model::date_group(session.updated, now);
                            if self.sort.by_date() && label != group {
                                group_header(ui, &label, group.is_empty());
                                group = label;
                            }
                            let height = measured.unwrap_or(ROW_HEIGHT);
                            let top = ui.cursor().top();
                            let selected = self.selected.as_deref() == Some(session.key().as_str());
                            if selected && self.scroll_list {
                                ui.scroll_to_rect(
                                    egui::Rect::from_min_size(
                                        egui::pos2(ui.max_rect().left(), top),
                                        egui::vec2(ui.max_rect().width(), height),
                                    ),
                                    Some(Align::Center),
                                );
                                self.scroll_list = false;
                            }
                            // A primeira linha é sempre desenhada para medir a
                            // altura real; as demais fora da tela só avançam o
                            // cursor, sem construir widgets.
                            let on_screen =
                                top + height >= clip.top() - 40.0 && top <= clip.bottom() + 40.0;
                            if !first && !on_screen {
                                ui.allocate_space(egui::vec2(0.0, height));
                                continue;
                            }
                            let key = session.key();
                            let hovered = self.hovered.as_deref() == Some(key.as_str());
                            let check = self.selecting.then(|| self.checked.contains(&key));
                            let (response, action) = session_row(
                                ui,
                                session,
                                selected,
                                hovered,
                                check,
                                &row_meta(session, self.message_count(session)),
                            );
                            if measured.is_none() {
                                measured = Some(response.rect.height());
                            }
                            first = false;
                            match action {
                                RowAction::Open => {
                                    if self.selecting {
                                        toggle_now = Some(key.clone());
                                    } else {
                                        select_now = Some(index);
                                    }
                                }
                                RowAction::Trash => trash_now = Some(key.clone()),
                                RowAction::None => {}
                            }
                            if response.hovered() {
                                hover_now = Some(key);
                            }
                        }
                    });
                self.visible = visible;

                let rect = ui.max_rect();
                ui.painter().vline(
                    rect.right(),
                    rect.y_range(),
                    Stroke::new(1.0, theme::hairline()),
                );
            });
        self.list_width = panel.response.rect.width();

        self.hovered = hover_now;
        if let Some(key) = toggle_now {
            self.toggle_checked(key);
        }
        if let Some(key) = trash_now {
            self.confirm = Some(Confirm::One(key));
        }
        if let Some(index) = select_now {
            let session = self.sessions[index].clone();
            self.select(&session);
        }
    }
}

pub(crate) fn session_row(
    ui: &mut Ui,
    session: &Session,
    selected: bool,
    hovered: bool,
    check: Option<bool>,
    meta: &str,
) -> (Response, RowAction) {
    let highlighted = selected || check == Some(true);
    let fill = if highlighted {
        theme::raised()
    } else if hovered {
        theme::hover()
    } else {
        Color32::TRANSPARENT
    };
    let mut trash_rect: Option<egui::Rect> = None;
    let mut toggled = false;
    let mut trash_clicked = false;

    let response = Frame::new()
        .fill(fill)
        .inner_margin(Margin {
            left: 16,
            right: 14,
            top: 7,
            bottom: 7,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Espaçamento fixo: a altura da linha tem que bater com ROW_HEIGHT.
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_min_height(ROW_CONTENT_HEIGHT);
            let mut trash_button = |ui: &mut Ui| {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::click());
                let over = response.hovered();
                if over || response.has_focus() {
                    ui.painter().rect_filled(rect, 5.0, theme::hover());
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let color = if over {
                    theme::danger()
                } else {
                    Color32::from_rgba_unmultiplied(
                        theme::danger().r(),
                        theme::danger().g(),
                        theme::danger().b(),
                        150,
                    )
                };
                trash_glyph(ui, rect, color);
                trash_rect = Some(rect);
                if response.clicked() {
                    trash_clicked = true;
                }
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, "Mover para a lixeira")
                });
            };
            ui.horizontal(|ui| {
                if let Some(checked) = check
                    && checkbox(ui, checked).clicked()
                {
                    toggled = true;
                }
                let reserve = if check.is_none() { 28.0 } else { 0.0 };
                let width = (ui.available_width() - reserve).max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 20.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(session.title_or_id())
                                    .font(theme::ui(14.0))
                                    .color(theme::text()),
                            )
                            .truncate(),
                        );
                    },
                );
                if check.is_none() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        trash_button(ui);
                    });
                }
            });
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
                ui.painter().circle_filled(
                    rect.center(),
                    3.0,
                    crate::modules::history::colors::source_color(session.source),
                );
                let reserve = 88.0;
                let width = (ui.available_width() - reserve).max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 18.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(session.project_name())
                                    .font(theme::mono(12.5))
                                    .color(theme::dim()),
                            )
                            .truncate(),
                        );
                        if !meta.is_empty() {
                            ui.add(
                                Label::new(
                                    RichText::new(format!("· {meta}"))
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                )
                                .truncate(),
                            );
                        }
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(Label::new(
                        RichText::new(session.updated_short())
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                    ));
                });
            });
        })
        .response;

    if highlighted {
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

    let response = response.interact(Sense::click()).on_hover_text(format!(
        "{}\n{}",
        session.source.label(),
        session.updated_str()
    ));
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, session.title_or_id()));

    let action = if toggled {
        RowAction::Open
    } else if trash_clicked {
        RowAction::Trash
    } else if response.clicked() {
        match trash_rect {
            Some(rect)
                if response
                    .hover_pos()
                    .is_some_and(|p| rect.expand(2.0).contains(p)) =>
            {
                RowAction::Trash
            }
            _ => RowAction::Open,
        }
    } else {
        RowAction::None
    };

    (response, action)
}

/// "42 msgs · opus-5-5": o que se sabe da conversa além do projeto.
pub(crate) fn row_meta(session: &Session, count: Option<usize>) -> String {
    let mut parts = Vec::new();
    if let Some(n) = count.filter(|n| *n > 0) {
        parts.push(if n == 1 {
            "1 msg".to_string()
        } else {
            format!("{n} msgs")
        });
    }
    let model = session
        .model
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_start_matches("claude-");
    if !model.is_empty() {
        parts.push(model.to_string());
    }
    parts.join(" · ")
}

pub(crate) fn group_header(ui: &mut Ui, label: &str, first: bool) {
    ui.add_space(if first { 8.0 } else { 14.0 });
    ui.horizontal(|ui| {
        ui.add_space(22.0);
        ui.label(
            RichText::new(label.to_uppercase())
                .font(theme::ui(10.5))
                .color(theme::faint()),
        );
    });
    ui.add_space(2.0);
}

pub(crate) fn period_chip(ui: &mut Ui, label: &str, active: bool) -> Response {
    let (text, fill, stroke) = if active {
        (theme::accent(), theme::accent_soft(), Stroke::NONE)
    } else {
        (
            theme::dim(),
            Color32::TRANSPARENT,
            Stroke::new(1.0, theme::hairline()),
        )
    };
    ui.add(
        Button::new(RichText::new(label).font(theme::ui(12.0)).color(text))
            .fill(theme::lit(ui, fill))
            .stroke(stroke)
            .corner_radius(20)
            .min_size(egui::vec2(0.0, 25.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::history::model::Source;

    #[test]
    fn row_height_matches_the_virtualized_constant() {
        let session = Session {
            source: Source::OpenCode,
            id: "abc".to_string(),
            title: "Uma conversa".to_string(),
            project: "/home/eu/dev/chathist".to_string(),
            updated: 0,
            preview: String::new(),
            model: "gpt".to_string(),
        };
        egui::__run_test_ui(|ui| {
            for (check, meta) in [
                (None, ""),
                (Some(false), "12 msgs · gpt"),
                (Some(true), "1 msg"),
            ] {
                let (response, _) = session_row(ui, &session, false, false, check, meta);
                assert_eq!(response.rect.height(), ROW_HEIGHT);
            }
        });
    }
}
