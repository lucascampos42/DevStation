//! Janelas modais: confirmações de exclusão e ajuda.

use eframe::egui;
use egui::{Align, Button, Color32, Frame, Label, Layout, Margin, RichText, Stroke};

use crate::modules::history::app::*;
use crate::modules::history::sources::{self};
use crate::modules::history::ui::header::{brand_mark, wordmark};
use crate::modules::history::ui::widgets::*;
use crate::theme;

impl App {
    pub(crate) fn confirm_modal(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        if let Some(confirm) = self.confirm.clone() {
            let (heading, lines, extra, keys) = match &confirm {
                Confirm::One(key) => {
                    let title = self
                        .sessions
                        .iter()
                        .find(|s| s.key() == *key)
                        .map(|s| s.title_or_id().to_string())
                        .unwrap_or_default();
                    (
                        "Mover para a lixeira?".to_string(),
                        vec![title],
                        None,
                        vec![key.clone()],
                    )
                }
                Confirm::Many(keys) => {
                    let lines: Vec<String> = keys
                        .iter()
                        .take(4)
                        .filter_map(|key| {
                            self.sessions
                                .iter()
                                .find(|s| &s.key() == key)
                                .map(|s| s.title_or_id().to_string())
                        })
                        .collect();
                    let extra =
                        (keys.len() > 4).then(|| format!("e mais {} conversa(s)", keys.len() - 4));
                    (
                        format!("Mover {} conversas para a lixeira?", keys.len()),
                        lines,
                        extra,
                        keys.clone(),
                    )
                }
            };
            let mut decision: Option<bool> = None;

            egui::Modal::new(egui::Id::unique("trash-confirm"))
                .frame(
                    Frame::new()
                        .fill(theme::raised())
                        .stroke(Stroke::new(1.0, theme::hairline()))
                        .corner_radius(14)
                        .inner_margin(Margin::same(24)),
                )
                .show(&ctx, |ui| {
                    ui.set_width(440.0);
                    ui.label(
                        RichText::new(&heading)
                            .font(theme::display(22.0))
                            .color(theme::text()),
                    );
                    ui.add_space(10.0);
                    for line in &lines {
                        ui.add(
                            Label::new(
                                RichText::new(line)
                                    .font(theme::ui(14.5))
                                    .color(theme::text()),
                            )
                            .truncate(),
                        );
                        ui.add_space(2.0);
                    }
                    if let Some(extra) = &extra {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(extra)
                                .font(theme::ui(13.0))
                                .color(theme::faint()),
                        );
                    }
                    ui.add_space(8.0);
                    let place = crate::modules::history::sources::trash_root()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|_| "a lixeira do chathist".to_string());
                    ui.label(
                        RichText::new(format!(
                            "As conversas são exportadas para {place} \
                             e removidas do app original. Feche o app original antes de confirmar."
                        ))
                        .font(theme::ui(12.5))
                        .color(theme::dim()),
                    );
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Cancelar")
                                        .font(theme::ui(13.5))
                                        .color(theme::dim()),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, theme::hairline()))
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            decision = Some(false);
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Mover")
                                        .font(theme::ui(13.5))
                                        .color(theme::bg()),
                                )
                                .fill(theme::danger())
                                .stroke(Stroke::NONE)
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            decision = Some(true);
                        }
                    });

                    if decision.is_none() {
                        let confirm = ctx.input(|i| {
                            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
                        });
                        if confirm {
                            decision = Some(true);
                        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                            decision = Some(false);
                        }
                    }
                });

            if let Some(confirmed) = decision {
                self.confirm = None;
                if confirmed {
                    if keys.len() == 1 {
                        self.trash_one(&keys[0]);
                    } else {
                        self.trash_many(keys);
                    }
                }
            }
        }
    }

    pub(crate) fn purge_modal(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        if let Some(path) = self.purge.clone()
            && let Some(entry) = self
                .trash_entries
                .iter()
                .find(|entry| entry.path == path)
                .cloned()
        {
            let mut decision: Option<bool> = None;

            egui::Modal::new(egui::Id::unique("purge-confirm"))
                .frame(
                    Frame::new()
                        .fill(theme::raised())
                        .stroke(Stroke::new(1.0, theme::hairline()))
                        .corner_radius(14)
                        .inner_margin(Margin::same(24)),
                )
                .show(&ctx, |ui| {
                    ui.set_width(440.0);
                    ui.label(
                        RichText::new("Apagar definitivamente?")
                            .font(theme::display(22.0))
                            .color(theme::text()),
                    );
                    ui.add_space(10.0);
                    ui.add(
                        Label::new(
                            RichText::new(entry.title_or_id())
                                .font(theme::ui(14.5))
                                .color(theme::text()),
                        )
                        .truncate(),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "O snapshot e o arquivo guardado na lixeira serão removidos. \
                             Não dá para desfazer.",
                        )
                        .font(theme::ui(12.5))
                        .color(theme::dim()),
                    );
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Cancelar")
                                        .font(theme::ui(13.5))
                                        .color(theme::dim()),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, theme::hairline()))
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            decision = Some(false);
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Apagar")
                                        .font(theme::ui(13.5))
                                        .color(theme::bg()),
                                )
                                .fill(theme::danger())
                                .stroke(Stroke::NONE)
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            decision = Some(true);
                        }
                    });

                    if decision.is_none() {
                        let confirm = ctx.input(|i| {
                            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
                        });
                        if confirm {
                            decision = Some(true);
                        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                            decision = Some(false);
                        }
                    }
                });

            if let Some(confirmed) = decision {
                self.purge = None;
                if confirmed {
                    self.status = match sources::purge(&entry) {
                        Ok(()) => "Apagado definitivamente".to_string(),
                        Err(err) => format!("Falha ao apagar: {err:#}"),
                    };
                    if self.trash_selected.as_deref() == Some(entry.path.as_path()) {
                        self.trash_selected = None;
                        self.trash_messages = None;
                    }
                    self.load_trash();
                }
            }
        }
    }

    pub(crate) fn empty_trash_modal(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        if self.empty_trash {
            let count = self.trash_entries.len();
            let mut decision: Option<bool> = None;

            egui::Modal::new(egui::Id::unique("empty-trash-confirm"))
                .frame(
                    Frame::new()
                        .fill(theme::raised())
                        .stroke(Stroke::new(1.0, theme::hairline()))
                        .corner_radius(14)
                        .inner_margin(Margin::same(24)),
                )
                .show(&ctx, |ui| {
                    ui.set_width(440.0);
                    ui.label(
                        RichText::new("Esvaziar a lixeira?")
                            .font(theme::display(22.0))
                            .color(theme::text()),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("{count} conversa(s) serão apagadas de vez."))
                            .font(theme::ui(14.5))
                            .color(theme::text()),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Os snapshots e os arquivos guardados na lixeira serão removidos. \
                             Não dá para desfazer.",
                        )
                        .font(theme::ui(12.5))
                        .color(theme::dim()),
                    );
                    ui.add_space(18.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Cancelar")
                                        .font(theme::ui(13.5))
                                        .color(theme::dim()),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, theme::hairline()))
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            decision = Some(false);
                        }
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("Esvaziar")
                                        .font(theme::ui(13.5))
                                        .color(theme::bg()),
                                )
                                .fill(theme::danger())
                                .stroke(Stroke::NONE)
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            decision = Some(true);
                        }
                    });

                    if decision.is_none() {
                        let confirm = ctx.input(|i| {
                            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
                        });
                        if confirm {
                            decision = Some(true);
                        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                            decision = Some(false);
                        }
                    }
                });

            if let Some(confirmed) = decision {
                self.empty_trash = false;
                if confirmed {
                    let mut failures = 0;
                    for entry in &self.trash_entries {
                        if sources::purge(entry).is_err() {
                            failures += 1;
                        }
                    }
                    self.status = if failures == 0 {
                        format!("{count} conversa(s) apagada(s) de vez")
                    } else {
                        format!("{failures} falha(s) ao apagar")
                    };
                    self.trash_selected = None;
                    self.trash_messages = None;
                    self.load_trash();
                }
            }
        }
    }

    /// Janela de ajuda: o que o app faz e todos os atalhos de teclado.
    pub(crate) fn show_help(&mut self, ctx: &egui::Context) {
        let cmd = crate::modules::history::ui::widgets::CMD_KEY;
        let features: [(&str, &str); 7] = [
            (
                "Buscar e filtrar",
                "Busca por título, projeto, id ou texto; filtros por app, período e projeto.",
            ),
            (
                "Ler",
                "Clique numa conversa para ver a transcrição completa.",
            ),
            (
                "Reabrir",
                "Copie o comando que retoma a conversa no app de origem.",
            ),
            (
                "Excluir",
                "Lixeira na linha, Selecionar para várias ou lixeira do projeto no filtro.",
            ),
            (
                "Lixeira",
                "Nada é apagado na hora: releia, apague de vez ou esvazie.",
            ),
            (
                "Essenciais",
                "MCPs e skills recomendados, com o comando de cada agente para copiar.",
            ),
            (
                "Tema",
                "Siga o sistema ou escolha claro ou escuro no canto superior.",
            ),
        ];
        let shortcuts: Vec<(Vec<&str>, &str)> = vec![
            (vec![cmd, "F"], "Focar a busca"),
            (
                vec!["Esc"],
                "Limpar a busca / sair da seleção ou da lixeira",
            ),
            (vec!["Delete"], "Excluir a conversa aberta ou as marcadas"),
            (vec!["Enter"], "Confirmar a exclusão (Espaço também)"),
            (vec!["Esc"], "Cancelar uma confirmação"),
            (vec!["↑", "↓"], "Percorrer e abrir as conversas da lista"),
            (vec!["F5"], "Atualizar a lista"),
            (vec![cmd, "R"], "Atualizar a lista"),
            (vec!["F1"], "Abrir ou fechar esta ajuda"),
        ];

        let response = egui::Modal::new(egui::Id::unique("help"))
            .frame(
                Frame::new()
                    .fill(theme::raised())
                    .stroke(Stroke::new(1.0, theme::hairline()))
                    .corner_radius(14)
                    .inner_margin(Margin::same(26)),
            )
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    brand_mark(ui, 36.0);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        wordmark(ui, 22.0);
                        ui.label(
                            RichText::new(format!(
                                "Como usar · {}",
                                crate::modules::history::ui::header::VERSION
                            ))
                            .font(theme::ui(12.5))
                            .color(theme::faint()),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("✕").font(theme::ui(13.0)).color(theme::dim()),
                                )
                                .frame(false),
                            )
                            .on_hover_text("Fechar (Esc)")
                            .clicked()
                        {
                            self.help = false;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Conversas locais de OpenCode, Claude Code, Codex, Goose e Antigravity.",
                    )
                    .font(theme::ui(13.0))
                    .color(theme::dim()),
                );

                ui.add_space(18.0);
                section_title(ui, "Funções");
                for (name, text) in features {
                    ui.horizontal_top(|ui| {
                        ui.add_sized(
                            [120.0, 20.0],
                            Label::new(
                                RichText::new(name)
                                    .font(theme::ui(13.5))
                                    .color(theme::text()),
                            ),
                        );
                        ui.add(
                            Label::new(
                                RichText::new(text)
                                    .font(theme::ui(13.0))
                                    .color(theme::dim()),
                            )
                            .wrap(),
                        );
                    });
                    ui.add_space(4.0);
                }

                ui.add_space(14.0);
                section_title(ui, "Atalhos");
                for (keys, text) in &shortcuts {
                    ui.horizontal(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(120.0, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for key in keys {
                                    keycap(ui, key);
                                }
                            },
                        );
                        ui.label(
                            RichText::new(*text)
                                .font(theme::ui(13.0))
                                .color(theme::dim()),
                        );
                    });
                    ui.add_space(2.0);
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "chathist {} · MIT",
                            crate::modules::history::ui::header::VERSION
                        ))
                        .font(theme::ui(11.5))
                        .color(theme::faint()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.hyperlink_to(
                            RichText::new("Lucas Campos")
                                .font(theme::ui(11.5))
                                .color(theme::dim()),
                            "https://github.com/lucascampos42",
                        );
                        ui.label(
                            RichText::new("desenvolvido por")
                                .font(theme::ui(11.5))
                                .color(theme::faint()),
                        );
                    });
                });
            });
        if response.should_close() {
            self.help = false;
        }
    }
}
