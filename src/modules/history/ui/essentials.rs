//! Aba "Essenciais": vitrine fixa de MCPs e skills, com o comando de
//! instalação de cada agente pronto para copiar.

use eframe::egui;
use egui::{Align, Button, Color32, Frame, Label, Layout, Margin, RichText, Sense, Stroke, Ui};

use crate::modules::history::app::*;
use crate::modules::history::essentials::{Agent, CATALOG, Essential, Kind};
use crate::modules::history::ui::list::period_chip;
use crate::theme;

impl App {
    /// Lista à esquerda: filtro MCP/Skill e os cards agrupados por categoria.
    pub(crate) fn essentials_panel(&mut self, ui: &mut Ui) {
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
                        RichText::new("Essenciais")
                            .font(theme::ui(12.5))
                            .color(theme::dim()),
                    );
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(format!("{}", self.visible_essentials().len()))
                            .font(theme::mono(11.0))
                            .color(theme::faint()),
                    );
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    for (label, kind) in [
                        ("Tudo", None),
                        ("MCP", Some(Kind::Mcp)),
                        ("Skills", Some(Kind::Skill)),
                    ] {
                        if period_chip(ui, label, self.essential_kind == kind).clicked() {
                            self.essential_kind = kind;
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Seleção fixa do que vale ter. Nada do seu histórico é lido; \
                         o app só copia o comando.",
                    )
                    .font(theme::ui(11.5))
                    .color(theme::faint()),
                );
            });

        let top = ui.cursor().top();
        ui.painter().hline(
            ui.max_rect().x_range(),
            top,
            Stroke::new(1.0, theme::hairline()),
        );

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut category = "";
                for index in self.visible_essentials() {
                    let item = &CATALOG[index];
                    if item.category != category {
                        category = item.category;
                        ui.add_space(if category.is_empty() { 0.0 } else { 6.0 });
                        Frame::new()
                            .inner_margin(Margin {
                                left: 22,
                                right: 22,
                                top: 8,
                                bottom: 4,
                            })
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(category.to_uppercase())
                                        .font(theme::ui(10.5))
                                        .color(theme::faint()),
                                );
                            });
                    }
                    if essential_row(ui, item, self.essential == index).clicked() {
                        self.essential = index;
                    }
                }
            });
    }

    pub(crate) fn visible_essentials(&self) -> Vec<usize> {
        let mut list: Vec<usize> = (0..CATALOG.len())
            .filter(|&i| self.essential_kind.is_none_or(|k| CATALOG[i].kind == k))
            .collect();
        // Mantém as categorias juntas, na ordem em que aparecem no catálogo.
        let order = |cat: &str| CATALOG.iter().position(|e| e.category == cat).unwrap_or(0);
        list.sort_by_key(|&i| (order(CATALOG[i].category), i));
        list
    }

    /// Detalhe à direita: descrição, por que usar e o comando por agente.
    pub(crate) fn essentials_detail(&mut self, ui: &mut Ui) {
        let Some(item) = CATALOG.get(self.essential) else {
            return;
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 34,
                        right: 34,
                        top: 26,
                        bottom: 26,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(760.0);
                        ui.horizontal(|ui| {
                            kind_badge(ui, item.kind);
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(item.category)
                                    .font(theme::ui(12.0))
                                    .color(theme::faint()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(item.name)
                                .font(theme::display(27.0))
                                .color(theme::text()),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            Label::new(
                                RichText::new(item.summary)
                                    .font(theme::ui(15.0))
                                    .color(theme::dim()),
                            )
                            .wrap(),
                        );
                        ui.add_space(18.0);
                        section(ui, "Por que usar");
                        ui.add(
                            Label::new(
                                RichText::new(item.why)
                                    .font(theme::ui(14.0))
                                    .color(theme::text()),
                            )
                            .wrap(),
                        );

                        ui.add_space(22.0);
                        section(ui, "Instalar");
                        ui.horizontal_wrapped(|ui| {
                            for agent in Agent::ALL {
                                let available = item.install(agent).is_some();
                                let chip = period_chip(ui, agent.label(), self.essential_agent == agent);
                                let chip = if available {
                                    chip
                                } else {
                                    chip.on_hover_text("Sem instalação direta neste agente")
                                };
                                if chip.clicked() {
                                    self.essential_agent = agent;
                                }
                            }
                        });
                        ui.add_space(10.0);
                        match item.install(self.essential_agent) {
                            Some(command) => {
                                if command_block(ui, &command) {
                                    ui.ctx().copy_text(command);
                                    self.status = format!(
                                        "Comando de {} para {} copiado",
                                        item.name,
                                        self.essential_agent.label()
                                    );
                                }
                            }
                            None => {
                                ui.label(
                                    RichText::new(format!(
                                        "{} não tem instalação direta para isto. Veja o repositório.",
                                        self.essential_agent.label()
                                    ))
                                    .font(theme::ui(13.0))
                                    .color(theme::faint()),
                                );
                            }
                        }
                        if !item.note.is_empty() {
                            ui.add_space(8.0);
                            ui.add(
                                Label::new(
                                    RichText::new(item.note)
                                        .font(theme::ui(12.5))
                                        .color(if item.needs_token() {
                                            theme::accent()
                                        } else {
                                            theme::faint()
                                        }),
                                )
                                .wrap(),
                            );
                        }

                        ui.add_space(22.0);
                        section(ui, "Fonte oficial");
                        ui.hyperlink_to(
                            RichText::new(item.url)
                                .font(theme::mono(12.0))
                                .color(theme::accent()),
                            item.url,
                        );
                        ui.add_space(14.0);
                        ui.add(
                            Label::new(
                                RichText::new(
                                    "Confira o comando na fonte antes de rodar: um MCP pode ler \
                                     arquivos e acessar a rede com as suas permissões.",
                                )
                                .font(theme::ui(11.5))
                                .color(theme::faint()),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}

fn section(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::ui(11.0))
            .color(theme::faint()),
    );
    ui.add_space(6.0);
}

fn kind_badge(ui: &mut Ui, kind: Kind) {
    let (fill, color) = match kind {
        Kind::Mcp => (theme::accent_soft(), theme::accent()),
        Kind::Skill => (theme::raised(), theme::dim()),
    };
    crate::modules::history::ui::widgets::pill(ui, kind.label(), color, fill);
}

fn essential_row(ui: &mut Ui, item: &Essential, selected: bool) -> egui::Response {
    let fill = if selected {
        theme::raised()
    } else {
        Color32::TRANSPARENT
    };
    let response = Frame::new()
        .fill(fill)
        .inner_margin(Margin {
            left: 22,
            right: 18,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(
                    Label::new(
                        RichText::new(item.name)
                            .font(theme::ui(14.0))
                            .color(theme::text()),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(item.kind.label())
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    );
                });
            });
            ui.add(
                Label::new(
                    RichText::new(item.summary)
                        .font(theme::ui(12.0))
                        .color(theme::dim()),
                )
                .truncate(),
            );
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
    let response = response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() && !selected {
        ui.painter()
            .rect_filled(response.rect, 0, theme::hover().gamma_multiply(0.5));
    }
    ui.painter().hline(
        response.rect.x_range(),
        response.rect.bottom(),
        Stroke::new(1.0, theme::hairline()),
    );
    response
}

/// Bloco de código com o comando e um botão Copiar. Devolve `true` ao copiar.
fn command_block(ui: &mut Ui, command: &str) -> bool {
    let mut copy = false;
    Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 80.0).max(120.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(command)
                                    .font(theme::mono(12.5))
                                    .color(theme::text()),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    let button = Button::new(
                        RichText::new("Copiar")
                            .font(theme::ui(12.0))
                            .color(theme::accent()),
                    )
                    .fill(theme::lit(ui, theme::accent_soft()))
                    .stroke(Stroke::NONE)
                    .corner_radius(6)
                    .min_size(egui::vec2(0.0, 28.0));
                    copy = ui.add(button).clicked();
                });
            });
        });
    copy
}
