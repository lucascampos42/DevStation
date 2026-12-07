//! Lista de repositórios à esquerda e alterações do repo selecionado à direita.

use eframe::egui;
use egui::{
    Align, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke, Ui, Vec2,
};

use super::{Changes, Repo, Repos};
use crate::theme;
use crate::ui::modals::confirm;
use crate::ui::widgets::{pill, section_title};

impl Repos {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(request) = self.confirm.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.confirm = None;
                    if let Some(job) = self.pending.take() {
                        self.run_compose(job);
                    }
                }
                Some(false) => {
                    self.confirm = None;
                    self.pending = None;
                }
                None => {}
            }
        }

        let mut refresh = false;
        let mut reopen = false;

        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    section_title(ui, "Pasta");
                    ui.add_sized(
                        [420.0, 24.0],
                        egui::TextEdit::singleline(&mut self.root)
                            .font(theme::mono(11.5))
                            .hint_text("~/development"),
                    );
                    if ui
                        .add(button("Varrer", false))
                        .on_hover_text("Procura repositórios Git até 3 níveis abaixo")
                        .clicked()
                    {
                        refresh = true;
                    }
                    if ui
                        .add(button("Recarregar repo", false))
                        .on_hover_text("Relê o status e os commits do repositório aberto")
                        .clicked()
                    {
                        reopen = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let scan = self
                            .scan
                            .lock()
                            .ok()
                            .map(|guard| guard.clone())
                            .unwrap_or_default();
                        if scan.loading {
                            pill(ui, "varrendo…", theme::dim(), theme::hover());
                        } else {
                            pill(
                                ui,
                                &format!("{} repositórios", scan.repos.len()),
                                theme::accent(),
                                theme::accent_soft(),
                            );
                        }
                    });
                });
            });
        if refresh {
            self.selected = None;
            self.refresh();
        }
        if reopen {
            self.reopen();
        }

        let scan = self
            .scan
            .lock()
            .ok()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let changes = self.changes.lock().ok().and_then(|guard| guard.clone());

        if let Some(error) = &scan.error {
            Frame::new()
                .inner_margin(Margin {
                    left: 22,
                    right: 22,
                    top: 0,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Falha ao varrer: {error}"))
                            .font(theme::mono(11.5))
                            .color(theme::danger()),
                    );
                });
        }

        egui::Panel::left("repos-list")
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
                            .show(ui, |ui| {
                                let mut toggle = None;
                                for repo in favorites_first(&scan.repos, &self.favorites, |r| {
                                    r.path.display().to_string()
                                }) {
                                    let key = repo.path.display().to_string();
                                    let selected =
                                        self.selected.as_deref() == Some(repo.path.as_path());
                                    let fav = self.favorites.contains(&key);
                                    let (response, star_clicked) = row(ui, repo, selected, fav);
                                    if star_clicked {
                                        toggle = Some(key);
                                    } else if response.clicked() {
                                        self.select(repo);
                                    }
                                    ui.add_space(2.0);
                                }
                                if let Some(key) = toggle {
                                    toggle_favorite(&mut self.favorites, key);
                                }
                                if scan.repos.is_empty() && !scan.loading {
                                    ui.add_space(20.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("Nenhum repositório Git nesta pasta")
                                                .font(theme::ui(12.5))
                                                .color(theme::faint()),
                                        );
                                    });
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
                    .show(ui, |ui| match changes {
                        Some(changes) => self.detail(ui, &changes),
                        None => {
                            ui.vertical_centered(|ui| {
                                ui.add_space(80.0);
                                ui.label(
                                    RichText::new("Nenhum repositório selecionado")
                                        .font(theme::display(19.0))
                                        .color(theme::dim()),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "Escolha um repositório na lista para ver as alterações.",
                                    )
                                    .font(theme::ui(12.5))
                                    .color(theme::faint()),
                                );
                            });
                        }
                    });
            });
    }
}

impl Repos {
    fn detail(&mut self, ui: &mut Ui, changes: &Changes) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(changes.path.rsplit('/').next().unwrap_or(&changes.path))
                    .font(theme::display(21.0))
                    .color(theme::text()),
            );
            ui.add_space(8.0);
            pill(
                ui,
                &format!("{} alteração(ões)", changes.files.len()),
                if changes.files.is_empty() {
                    theme::dim()
                } else {
                    theme::accent()
                },
                theme::accent_soft(),
            );
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(&changes.path)
                .font(theme::mono(11.0))
                .color(theme::faint()),
        );
        if let Some(error) = &changes.error {
            ui.add_space(10.0);
            ui.label(
                RichText::new(error)
                    .font(theme::mono(11.5))
                    .color(theme::danger()),
            );
        }
        ui.add_space(14.0);

        if let Some(file) = &changes.compose {
            ui.horizontal(|ui| {
                pill(ui, "Docker Compose", theme::accent(), theme::accent_soft());
                ui.label(
                    RichText::new(file)
                        .font(theme::mono(11.0))
                        .color(theme::faint()),
                );
                ui.add_space(6.0);
                if ui
                    .add(button("Subir", false))
                    .on_hover_text("docker compose up -d")
                    .clicked()
                {
                    self.ask_compose(&changes.dir, file, false);
                }
                if ui
                    .add(button("Derrubar", true))
                    .on_hover_text("docker compose down (pede confirmação)")
                    .clicked()
                {
                    self.ask_compose(&changes.dir, file, true);
                }
                if let Some(message) = self.message.lock().ok().and_then(|guard| guard.clone()) {
                    ui.add_space(8.0);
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
            ui.add_space(14.0);
        }

        if !changes.branches.is_empty() {
            section_title(ui, "Branches");
            ui.horizontal_wrapped(|ui| {
                for branch in changes.branches.iter().take(30) {
                    ui.label(
                        RichText::new(branch)
                            .font(theme::mono(11.0))
                            .color(theme::dim()),
                    );
                    ui.add_space(10.0);
                }
            });
            ui.add_space(14.0);
        }

        section_title(ui, "Alterações");
        if changes.files.is_empty() {
            ui.label(
                RichText::new("Árvore limpa")
                    .font(theme::ui(12.0))
                    .color(theme::dim()),
            );
        } else {
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (code, file) in changes.files.iter().take(80) {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [28.0, 16.0],
                                Label::new(
                                    RichText::new(code)
                                        .font(theme::mono(10.5))
                                        .color(code_color(code)),
                                ),
                            );
                            ui.add(
                                Label::new(
                                    RichText::new(file)
                                        .font(theme::mono(11.0))
                                        .color(theme::text()),
                                )
                                .truncate(),
                            );
                        });
                        ui.add_space(2.0);
                    }
                });
        }
        ui.add_space(16.0);

        section_title(ui, "Últimos commits");
        for (meta, subject) in &changes.commits {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [170.0, 16.0],
                    Label::new(
                        RichText::new(meta)
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    )
                    .truncate(),
                );
                ui.add(
                    Label::new(
                        RichText::new(subject)
                            .font(theme::ui(12.0))
                            .color(theme::dim()),
                    )
                    .truncate(),
                );
            });
            ui.add_space(3.0);
        }
    }
}

fn code_color(code: &str) -> Color32 {
    match code {
        "A" | "??" | "AM" | "AD" => theme::accent(),
        "D" | "DD" => theme::danger(),
        "M" | "MM" | "MD" => theme::text(),
        _ => theme::dim(),
    }
}

fn button(label: &str, danger: bool) -> egui::Button<'static> {
    let color = if danger {
        theme::danger()
    } else {
        theme::text()
    };
    egui::Button::new(RichText::new(label).font(theme::ui(12.5)).color(color))
        .fill(theme::raised())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(8)
        .min_size(Vec2::new(0.0, 26.0))
}

/// Favoritos primeiro, mantendo a ordem original dentro de cada grupo.
pub(super) fn favorites_first<'a, T>(
    items: &'a [T],
    favorites: &[String],
    key: impl Fn(&T) -> String,
) -> Vec<&'a T> {
    let mut sorted: Vec<&T> = items.iter().collect();
    sorted.sort_by_key(|item| !favorites.contains(&key(item)));
    sorted
}

pub(super) fn toggle_favorite(favorites: &mut Vec<String>, key: String) {
    if let Some(i) = favorites.iter().position(|f| *f == key) {
        favorites.remove(i);
    } else {
        favorites.push(key);
    }
}

/// Estrela clicável na borda direita da linha; devolve true se foi clicada.
pub(super) fn star(ui: &mut Ui, row: egui::Rect, id: egui::Id, on: bool) -> bool {
    let rect = egui::Rect::from_center_size(
        egui::pos2(row.right() - 16.0, row.center().y),
        Vec2::splat(22.0),
    );
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if on {
            "Remover dos favoritos"
        } else {
            "Favoritar (fixa no topo)"
        });
    let color = if on {
        theme::accent()
    } else if response.hovered() {
        theme::dim()
    } else {
        theme::hairline()
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        if on { "★" } else { "☆" },
        theme::ui(15.0),
        color,
    );
    response.clicked()
}

fn row(ui: &mut Ui, repo: &Repo, selected: bool, favorite: bool) -> (Response, bool) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected {
        ui.painter().rect_filled(rect, 8.0, theme::hover());
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, theme::hover().gamma_multiply(0.55));
    }
    let dot = if repo.dirty == 0 {
        theme::faint()
    } else {
        theme::accent()
    };
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 3.5, dot);
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.top() + 9.0),
        egui::Align2::LEFT_TOP,
        &repo.name,
        theme::ui(13.0),
        theme::text(),
    );
    let mut subtitle = format!("{} · {}", repo.branch, elide(&repo.last, 36));
    if let Some(compose) = &repo.compose {
        subtitle.push_str(" · ");
        subtitle.push_str(compose);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.bottom() - 20.0),
        egui::Align2::LEFT_TOP,
        elide(&subtitle, 52),
        theme::mono(10.5),
        theme::faint(),
    );
    let mut right = if repo.dirty > 0 {
        format!("{} ±", repo.dirty)
    } else {
        "limpo".to_string()
    };
    if repo.ahead > 0 || repo.behind > 0 {
        right.push_str(&format!(" ↑{} ↓{}", repo.ahead, repo.behind));
    }
    ui.painter().text(
        egui::pos2(rect.right() - 34.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        right,
        theme::mono(10.5),
        theme::dim(),
    );
    let star_clicked = star(ui, rect, response.id.with("star"), favorite);
    (response, star_clicked)
}

fn elide(text: &str, max: usize) -> String {
    crate::format::elide(text, max)
}
