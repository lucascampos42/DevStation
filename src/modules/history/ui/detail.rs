//! Conversa aberta: cabeçalho, comando de reabertura e transcrição.

use eframe::egui;
use egui::{
    Align, Button, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke, Ui,
};

use crate::modules::history::app::*;
use crate::modules::history::export::*;
use crate::modules::history::model::{self, Message, Role, Session};
use crate::modules::history::search::*;
use crate::modules::history::ui::widgets::*;
use crate::theme;

impl App {
    pub(crate) fn detail_panel(&mut self, ui: &mut Ui) {
        let selected = self
            .selected
            .as_ref()
            .and_then(|key| self.sessions.iter().find(|s| &s.key() == key).cloned());

        let mut reload_detail = false;
        let mut ask_trash = false;
        let mut export_status: Option<String> = None;

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                if self.view == View::Essentials {
                    self.essentials_detail(ui);
                    return;
                }
                if self.trash {
                    self.trash_detail(ui);
                    return;
                }

                let Some(session) = &selected else {
                    empty_detail(ui);
                    return;
                };

                Frame::new()
                    .inner_margin(Margin {
                        left: 34,
                        right: 34,
                        top: 20,
                        bottom: 18,
                    })
                    .show(ui, |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            // Botões ficam no topo à direita; o título ocupa o resto
                            // da largura e quebra linha sem empurrá-los para baixo.
                            ui.horizontal(|ui| {
                                let mut trash = trash_button(ui);
                                if self.confirm.is_none() {
                                    trash = trash.on_hover_text("Mover para a lixeira (Delete)");
                                }
                                if trash.clicked() {
                                    ask_trash = true;
                                }
                                if ui
                                    .add(
                                        Button::new(
                                            RichText::new("Recarregar")
                                                .font(theme::ui(12.5))
                                                .color(theme::dim()),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    reload_detail = true;
                                }
                                if let Some(detail) =
                                    self.detail.as_ref().filter(|d| d.key == session.key())
                                {
                                    let md = model::markdown(session, &detail.messages);
                                    ui.menu_button(
                                        RichText::new("Exportar")
                                            .font(theme::ui(12.5))
                                            .color(theme::dim()),
                                        |ui| {
                                            if ui.button("Copiar como Markdown").clicked() {
                                                ui.ctx().copy_text(md.clone());
                                                export_status = Some(
                                                    "Conversa copiada como Markdown".to_string(),
                                                );
                                                ui.close();
                                            }
                                            if ui.button("Salvar .md em Downloads").clicked() {
                                                export_status =
                                                    Some(match save_markdown(session, &md) {
                                                        Ok(path) => {
                                                            format!("Salvo em {}", path.display())
                                                        }
                                                        Err(err) => {
                                                            format!("Falha ao salvar: {err:#}")
                                                        }
                                                    });
                                                ui.close();
                                            }
                                        },
                                    );
                                }
                            });
                            ui.add_space(16.0);
                            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                                ui.add(
                                    Label::new(
                                        RichText::new(session.title_or_id())
                                            .font(theme::display(27.0))
                                            .color(theme::text()),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                        if !session.project.is_empty() {
                            ui.add_space(4.0);
                            ui.add(
                                Label::new(
                                    RichText::new(&session.project)
                                        .font(theme::mono(11.5))
                                        .color(theme::faint()),
                                )
                                .truncate(),
                            );
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let color =
                                crate::modules::history::colors::source_color(session.source);
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(6.0, 6.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 3.0, color);
                            ui.label(
                                RichText::new(session.source.label())
                                    .font(theme::ui(12.0))
                                    .color(color),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(session.updated_short())
                                    .font(theme::ui(12.0))
                                    .color(theme::dim()),
                            );
                            ui.add_space(4.0);
                            ui.add(
                                Label::new(
                                    RichText::new(&session.id)
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                )
                                .truncate(),
                            );
                        });

                        ui.add_space(14.0);
                        reopen_row(ui, session, &mut self.status);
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
                                match &self.detail {
                                    Some(detail) if detail.key == session.key() => {
                                        let needle = crate::modules::history::search::fold(
                                            self.filter.trim(),
                                        );
                                        let hits: usize = detail
                                            .messages
                                            .iter()
                                            .map(|m| match_ranges(&m.text, &needle).len())
                                            .sum();
                                        if hits > 0 {
                                            pill(
                                                ui,
                                                &format!(
                                                    "{hits} ocorrência(s) de “{}”",
                                                    self.filter.trim()
                                                ),
                                                theme::accent(),
                                                theme::accent_soft(),
                                            );
                                        }
                                        transcript_ui(
                                            ui,
                                            &detail.messages,
                                            &needle,
                                            &mut self.scroll_match,
                                        );
                                    }
                                    _ => {
                                        ui.label(
                                            RichText::new("Carregando…")
                                                .font(theme::ui(13.0))
                                                .color(theme::faint()),
                                        );
                                    }
                                }
                                ui.add_space(48.0);
                            });
                        });
                    });
            });

        if reload_detail {
            self.detail = None;
            self.detail_pending = None;
        }
        if let Some(status) = export_status {
            self.status = status;
        }
        if ask_trash && let Some(key) = &self.selected {
            self.confirm = Some(Confirm::One(key.clone()));
        }
    }
}

pub(crate) fn reopen_row(ui: &mut Ui, session: &Session, status: &mut String) {
    let Some(command) = session.reopen_command() else {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("reabrir")
                    .font(theme::ui(11.5))
                    .color(theme::faint()),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("sem comando — abra o app e use o histórico")
                    .font(theme::ui(11.5))
                    .color(theme::faint()),
            );
        });
        return;
    };

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("reabrir")
                .font(theme::ui(11.5))
                .color(theme::faint()),
        );
        ui.add_space(4.0);

        let reserved = 80.0;
        let width = (ui.available_width() - reserved).max(120.0);
        let command_response = ui
            .allocate_ui_with_layout(
                egui::vec2(width, 26.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    Frame::new()
                        .fill(theme::panel())
                        .stroke(Stroke::new(1.0, theme::hairline()))
                        .corner_radius(6)
                        .inner_margin(Margin::symmetric(9, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                Label::new(
                                    RichText::new(&command)
                                        .font(theme::mono(11.0))
                                        .color(theme::dim()),
                                )
                                .truncate(),
                            );
                        });
                },
            )
            .response
            .interact(Sense::click())
            .on_hover_text("Clique para copiar");

        if command_response.clicked() {
            ui.ctx().copy_text(command.clone());
            *status = "Comando copiado".to_string();
        }

        let copy = Button::new(
            RichText::new("Copiar")
                .font(theme::ui(11.5))
                .color(theme::dim()),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(6)
        .min_size(egui::vec2(0.0, 26.0));
        if ui.add(copy).clicked() {
            ui.ctx().copy_text(command.clone());
            *status = "Comando copiado".to_string();
        }

        let open = Button::new(
            RichText::new("Abrir")
                .font(theme::ui(11.5))
                .color(theme::accent()),
        )
        .fill(theme::accent_soft())
        .stroke(Stroke::new(1.0, theme::accent().gamma_multiply(0.4)))
        .corner_radius(6)
        .min_size(egui::vec2(0.0, 26.0));
        if ui
            .add(open)
            .on_hover_text("Abre o agente no terminal, na pasta do projeto")
            .clicked()
        {
            match open_in_terminal(session) {
                Ok(message) => *status = message,
                Err(err) => {
                    ui.ctx().copy_text(command.clone());
                    *status = format!("{err}; comando copiado");
                }
            }
        }
    });
}

fn open_in_terminal(session: &Session) -> Result<String, String> {
    let Some(argv) = session.reopen_argv() else {
        return Err("Esta fonte não tem comando de reabertura".to_string());
    };
    let project = session.project.trim();
    let dir = (!project.is_empty() && std::path::Path::new(project).is_dir()).then_some(project);
    const TERMINALS: [(&str, &[&str]); 7] = [
        ("xdg-terminal-exec", &[]),
        ("kgx", &["--"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("alacritty", &["-e"]),
        ("kitty", &[]),
        ("xterm", &["-e"]),
    ];
    for (program, prefix) in TERMINALS {
        let mut command = std::process::Command::new(program);
        command.args(prefix).args(&argv);
        if let Some(dir) = dir {
            command.current_dir(dir);
        }
        match command.spawn() {
            Ok(_) => return Ok(format!("Abrindo no terminal ({program})")),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("Falha ao abrir {program}: {err}")),
        }
    }
    Err("Nenhum terminal encontrado".to_string())
}

pub(crate) fn empty_detail(ui: &mut Ui) {
    let center = ui.max_rect().center();

    ui.painter().text(
        center + egui::vec2(0.0, 0.0),
        egui::Align2::CENTER_CENTER,
        "Escolha uma conversa na lista",
        theme::ui(15.0),
        theme::dim(),
    );
    ui.painter().text(
        center + egui::vec2(0.0, 66.0),
        egui::Align2::CENTER_CENTER,
        "OpenCode, Claude Code, Codex, Goose e Antigravity, num só lugar.",
        theme::ui(13.0),
        theme::faint(),
    );
}

/// `needle` em minúsculas destaca os trechos encontrados; com `scroll_first`
/// a área rola até a primeira mensagem que tem um deles.
pub(crate) fn transcript_ui(
    ui: &mut Ui,
    messages: &[Message],
    needle: &str,
    scroll_first: &mut bool,
) {
    if messages.is_empty() {
        ui.label(
            RichText::new("Sem texto recuperável nesta conversa.")
                .font(theme::ui(13.0))
                .color(theme::faint()),
        );
        return;
    }

    let mut previous: Option<Role> = None;

    for message in messages {
        if message.role == Role::Tool {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("⚙ {}", message.text))
                    .font(theme::mono(11.5))
                    .color(theme::faint()),
            );
            previous = None;
            continue;
        }

        let repeated = previous == Some(message.role);
        ui.add_space(if repeated { 8.0 } else { 18.0 });
        if !repeated {
            ui.label(
                RichText::new(message.role.label())
                    .font(theme::ui(11.5))
                    .color(crate::modules::history::colors::role_color(message.role)),
            );
            ui.add_space(4.0);
        }

        if message.role == Role::User {
            Frame::new()
                .fill(theme::raised())
                .corner_radius(10)
                .inner_margin(Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let response = ui.add(
                        Label::new(body_job(&message.text, 15.0, theme::text(), needle)).wrap(),
                    );
                    scroll_if_match(&response, &message.text, needle, scroll_first);
                });
        } else {
            let color = if message.role == Role::System {
                theme::dim()
            } else {
                theme::text()
            };
            let response = ui.add(Label::new(body_job(&message.text, 15.0, color, needle)).wrap());
            scroll_if_match(&response, &message.text, needle, scroll_first);
        }
        previous = Some(message.role);
    }
}

pub(crate) fn scroll_if_match(
    response: &Response,
    text: &str,
    needle: &str,
    scroll_first: &mut bool,
) {
    if *scroll_first && !match_ranges(text, needle).is_empty() {
        response.scroll_to_me(Some(Align::Center));
        *scroll_first = false;
    }
}

pub(crate) fn body_job(
    text: &str,
    size: f32,
    color: Color32,
    needle: &str,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let format = egui::TextFormat {
        font_id: theme::ui(size),
        color,
        line_height: Some(size * 1.6),
        ..Default::default()
    };
    let highlight = egui::TextFormat {
        color: theme::text(),
        background: Color32::from_rgba_unmultiplied(0xf5, 0xc2, 0x42, 90),
        ..format.clone()
    };
    let mut at = 0;
    for range in match_ranges(text, needle) {
        job.append(&text[at..range.start], 0.0, format.clone());
        job.append(&text[range.clone()], 0.0, highlight.clone());
        at = range.end;
    }
    job.append(&text[at..], 0.0, format);
    job
}
