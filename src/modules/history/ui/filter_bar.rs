//! Barra de filtros compacta: uma pílula por filtro (Apps, Período, Projeto,
//! Ordenar), cada uma com um menu. As pílulas quebram linha sozinhas quando o
//! painel fica estreito, e os filtros ativos aparecem embaixo com ✕.

use eframe::egui;
use egui::{Button, Color32, PopupCloseBehavior, Response, RichText, Stroke, TextEdit, Ui};

use crate::modules::history::app::*;
use crate::modules::history::filters::*;
use crate::modules::history::model::{Session, Source};
use crate::modules::history::ui::widgets::trash_button;
use crate::theme;

/// Pílula com seta. Destacada quando o filtro foge do padrão.
fn pill(ui: &mut Ui, text: &str, active: bool) -> Response {
    let (fg, fill, stroke) = if active {
        (theme::accent(), theme::accent_soft(), Stroke::NONE)
    } else {
        (
            theme::dim(),
            Color32::TRANSPARENT,
            Stroke::new(1.0, theme::hairline()),
        )
    };
    // Texto longo (nome de projeto) é cortado: as quatro pílulas precisam
    // caber numa linha mesmo com o painel na largura mínima.
    let text: String = if text.chars().count() > 14 {
        format!("{}…", text.chars().take(13).collect::<String>())
    } else {
        text.to_string()
    };
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
        ui.add(
            Button::new(
                RichText::new(format!("{text} ▾"))
                    .font(theme::ui(12.0))
                    .color(fg),
            )
            .fill(fill)
            .stroke(stroke)
            .corner_radius(20)
            .min_size(egui::vec2(0.0, 26.0)),
        )
    })
    .inner
}

/// Menu preso à pílula, que só fecha ao clicar fora (ou com `ui.close()`).
fn menu(response: &Response, width: f32, content: impl FnOnce(&mut Ui)) {
    egui::Popup::from_toggle_button_response(response)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .width(width)
        .show(|ui| {
            ui.set_min_width(width);
            content(ui);
        });
}

/// Linha de menu com texto à esquerda e contagem à direita.
fn option(ui: &mut Ui, selected: bool, label: &str, count: usize) -> Response {
    ui.selectable_label(selected, format!("{label}   {count}"))
}

impl App {
    pub(crate) fn filter_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            self.apps_pill(ui);
            self.period_pill(ui);
            self.project_pill(ui);
            self.sort_pill(ui);
        });

        if self.has_filters() {
            ui.add_space(8.0);
            self.active_filters(ui);
        }
    }

    fn present_sources(&self) -> Vec<Source> {
        Source::ALL
            .into_iter()
            .filter(|s| self.source_count(*s) > 0)
            .collect()
    }

    fn apps_pill(&mut self, ui: &mut Ui) {
        let present = self.present_sources();
        let on: Vec<Source> = present
            .iter()
            .copied()
            .filter(|s| self.enabled.contains(s))
            .collect();
        let all = on.len() == present.len();
        let text = match on.as_slice() {
            _ if all => "Apps".to_string(),
            [] => "Nenhum app".to_string(),
            [one] => one.label().to_string(),
            many => format!("{} apps", many.len()),
        };
        let response = pill(ui, &text, !all).on_hover_text("Filtrar por app");
        menu(&response, 210.0, |ui| {
            for source in present {
                let mut checked = self.enabled.contains(&source);
                let label = format!("{}   {}", source.label(), self.source_count(source));
                if ui
                    .checkbox(
                        &mut checked,
                        RichText::new(label)
                            .color(crate::modules::history::colors::source_color(source)),
                    )
                    .changed()
                {
                    if checked {
                        self.enabled.push(source);
                    } else {
                        self.enabled.retain(|s| *s != source);
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.small_button("Todos").clicked() {
                    self.enabled = Source::ALL.to_vec();
                }
                if ui.small_button("Nenhum").clicked() {
                    self.enabled.clear();
                }
            });
        });
    }

    fn period_pill(&mut self, ui: &mut Ui) {
        let text = if self.period == Period::Any {
            "Período"
        } else {
            self.period.label()
        };
        let response = pill(ui, text, self.period != Period::Any)
            .on_hover_text("Filtrar pela última atividade");
        menu(&response, 170.0, |ui| {
            let now = chrono::Local::now();
            for period in Period::ALL {
                let count = self
                    .sessions
                    .iter()
                    .filter(|s| period.contains(s.updated, now))
                    .count();
                if option(ui, self.period == period, period.label(), count).clicked() {
                    self.period = period;
                    ui.close();
                }
            }
        });
    }

    fn project_pill(&mut self, ui: &mut Ui) {
        let text = self
            .project_filter
            .as_deref()
            .map(Session::project_label)
            .unwrap_or_else(|| "Projeto".to_string());
        let response = pill(ui, &text, self.project_filter.is_some()).on_hover_text(
            self.project_filter
                .as_deref()
                .unwrap_or("Filtrar por projeto"),
        );
        let projects = self.projects_cache.clone();
        menu(&response, 280.0, |ui| {
            let query_edit = ui.add(
                TextEdit::singleline(&mut self.project_query)
                    .hint_text("Filtrar projetos…")
                    .desired_width(f32::INFINITY),
            );
            if !query_edit.has_focus() && self.project_query.is_empty() {
                query_edit.request_focus();
            }
            ui.add_space(4.0);
            let needle = crate::modules::history::search::fold(self.project_query.trim());
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    if needle.is_empty()
                        && option(
                            ui,
                            self.project_filter.is_none(),
                            "Todos os projetos",
                            self.sessions.len(),
                        )
                        .clicked()
                    {
                        self.project_filter = None;
                        ui.close();
                    }
                    // Mais conversas primeiro: os projetos que você mais usa no topo.
                    let mut list: Vec<&(String, String)> = projects
                        .iter()
                        .filter(|(path, label)| {
                            needle.is_empty()
                                || crate::modules::history::search::fold(label).contains(&needle)
                                || crate::modules::history::search::fold(path).contains(&needle)
                        })
                        .collect();
                    list.sort_by_key(|(path, _)| std::cmp::Reverse(self.project_size(path)));
                    for (path, label) in list {
                        let active = self.project_filter.as_deref() == Some(path.as_str());
                        let response =
                            option(ui, active, label, self.project_size(path)).on_hover_text(path);
                        if response.clicked() {
                            self.project_filter = Some(path.clone());
                            self.project_query.clear();
                            ui.close();
                        }
                    }
                });

            if let Some(project) = self.project_filter.clone() {
                ui.separator();
                ui.horizontal(|ui| {
                    let size = self.project_size(&project);
                    let trash = trash_button(ui).on_hover_text(format!(
                        "Mover as {size} conversas deste projeto para a lixeira"
                    ));
                    ui.label(
                        RichText::new(format!("Excluir as {size} conversas do projeto"))
                            .font(theme::ui(12.0))
                            .color(theme::danger()),
                    );
                    if trash.clicked() {
                        let keys: Vec<String> = self
                            .sessions
                            .iter()
                            .filter(|s| s.project == project)
                            .map(|s| s.key())
                            .collect();
                        if !keys.is_empty() {
                            self.confirm = Some(Confirm::Many(keys));
                        }
                        ui.close();
                    }
                });
            }
        });
    }

    fn sort_pill(&mut self, ui: &mut Ui) {
        let response = pill(ui, self.sort.short_label(), false).on_hover_text("Ordenar a lista");
        menu(&response, 170.0, |ui| {
            for option in SortBy::ALL {
                if ui
                    .selectable_label(self.sort == option, option.label())
                    .clicked()
                {
                    self.sort = option;
                    ui.close();
                }
            }
        });
    }

    /// Filtros ativos como etiquetas removíveis, e "Limpar" para todos.
    fn active_filters(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            let present = self.present_sources();
            let off = present.iter().filter(|s| !self.enabled.contains(s)).count();
            if off > 0
                && removable(
                    ui,
                    &format!("{} de {} apps", present.len() - off, present.len()),
                )
            {
                self.enabled = Source::ALL.to_vec();
            }
            if self.period != Period::Any && removable(ui, self.period.label()) {
                self.period = Period::Any;
            }
            if let Some(project) = self.project_filter.clone()
                && removable(ui, &Session::project_label(&project))
            {
                self.project_filter = None;
            }
            if !self.filter.trim().is_empty() && removable(ui, &format!("“{}”", self.filter.trim()))
            {
                self.filter.clear();
            }
            if ui
                .add(
                    Button::new(
                        RichText::new("Limpar")
                            .font(theme::ui(12.0))
                            .color(theme::accent()),
                    )
                    .frame(false),
                )
                .on_hover_text("Remover todos os filtros")
                .clicked()
            {
                self.clear_filters();
            }
        });
    }
}

/// Etiqueta "valor ✕". Devolve `true` quando clicada (remove o filtro).
fn removable(ui: &mut Ui, text: &str) -> bool {
    let label: String = if text.chars().count() > 28 {
        format!("{}…", text.chars().take(27).collect::<String>())
    } else {
        text.to_string()
    };
    ui.add(
        Button::new(
            RichText::new(format!("{label}  ✕"))
                .font(theme::ui(11.5))
                .color(theme::dim()),
        )
        .fill(theme::raised())
        .stroke(Stroke::NONE)
        .corner_radius(6)
        .min_size(egui::vec2(0.0, 22.0)),
    )
    .on_hover_text("Remover este filtro")
    .clicked()
}
