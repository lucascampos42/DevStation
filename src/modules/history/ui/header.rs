//! Cabeçalho: marca, seletor de tema, atualizar e ajuda.

use eframe::egui;
use egui::{
    Align, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke, StrokeKind, Ui,
};

use crate::modules::history::app::*;
use crate::modules::history::ui::widgets::*;
use crate::theme;

impl App {
    pub(crate) fn header_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("header")
            .exact_size(60.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(20.0);
                    brand_mark(ui, 32.0);
                    ui.add_space(10.0);
                    wordmark(ui, 20.0).on_hover_text(format!("chathist {VERSION}"));
                    ui.add_space(16.0);
                    // Divisória fina entre a marca e as abas.
                    let (sep, _) = ui.allocate_exact_size(egui::vec2(1.0, 22.0), Sense::hover());
                    ui.painter().rect_filled(sep, 0.0, theme::hairline());
                    ui.add_space(12.0);
                    if let Some(view) = view_tabs(ui, self.view) {
                        self.view = view;
                        if view == View::Essentials {
                            self.trash = false;
                        }
                        self.status.clear();
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(20.0);
                        if help_button(ui).clicked() {
                            self.help = true;
                        }
                        ui.add_space(8.0);
                        if round_button(ui, "⟳", theme::ui(16.0))
                            .on_hover_text(
                                "Atualizar a lista (F5)\nTambém atualiza sozinho ao voltar para a janela",
                            )
                            .clicked()
                        {
                            self.reload();
                        }
                        ui.add_space(8.0);
                        pill(
                            ui,
                            &format!("{} conversas", self.sessions.len()),
                            theme::accent(),
                            theme::accent_soft(),
                        );
                        ui.add_space(8.0);
                        if theme_switch(ui, &mut self.theme) {
                            ctx.set_theme(self.theme);
                            theme::apply_palette(&ctx, theme::resolve(&ctx, self.theme));
                        }
                    });
                });

                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    Stroke::new(1.0, theme::hairline()),
                );
            });
    }

    pub(crate) fn status_panel(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("history-status")
            .exact_size(32.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(22.0);
                    let summary = if self.trash {
                        format!("{} na lixeira", self.trash_entries.len())
                    } else {
                        format!(
                            "{} de {} conversas",
                            self.visible.len(),
                            self.sessions.len()
                        )
                    };
                    ui.label(
                        RichText::new(summary)
                            .font(theme::mono(11.5))
                            .color(theme::faint()),
                    );
                    if self.index_is_capped() {
                        ui.add_space(10.0);
                        ui.add(
                            Label::new(
                                RichText::new("busca no texto parcial")
                                    .font(theme::ui(11.5))
                                    .color(theme::faint()),
                            )
                            .sense(Sense::hover()),
                        )
                        .on_hover_text(
                            "O índice passou de 64 MiB; conversas muito antigas podem não ser \
                             encontradas pelo conteúdo. A busca por título e projeto continua.",
                        );
                    }
                    if !self.status.is_empty() {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(&self.status)
                                .font(theme::ui(12.0))
                                .color(theme::dim()),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(22.0);
                        ui.label(
                            RichText::new(VERSION)
                                .font(theme::mono(11.5))
                                .color(theme::faint()),
                        );
                        let update = self.update.lock().ok().and_then(|u| u.clone());
                        if let Some(release) = update {
                            ui.add_space(10.0);
                            ui.hyperlink_to(
                                RichText::new(format!("↑ nova versão {}", release.tag))
                                    .font(theme::ui(12.0))
                                    .color(theme::accent()),
                                release.url,
                            )
                            .on_hover_text("Abrir a página do release no GitHub");
                        }
                        if !self.warnings.is_empty() {
                            ui.add_space(12.0);
                            ui.add(
                                Label::new(
                                    RichText::new(format!(
                                        "{} fonte(s) com aviso",
                                        self.warnings.len()
                                    ))
                                    .font(theme::ui(12.0))
                                    .color(theme::accent()),
                                )
                                .sense(Sense::hover()),
                            )
                            .on_hover_text(self.warnings.join("\n"));
                        }
                    });
                });
                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.top(),
                    Stroke::new(1.0, theme::hairline()),
                );
            });
    }
}

/// Logo do app (o mesmo ícone da janela e do instalador) em 128 px, carregada
/// uma vez como textura e guardada na memória do egui.
pub(crate) fn logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("brand-logo");
    if let Some(texture) = ctx.data_mut(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/chathist.png")).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let texture = ctx.load_texture("brand-logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

pub(crate) fn brand_mark(ui: &mut Ui, side: f32) {
    let size = egui::vec2(side, side);
    if let Some(texture) = logo_texture(ui.ctx()) {
        ui.add(egui::Image::new(&texture).fit_to_exact_size(size));
    } else {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, side * 0.22, theme::accent());
    }
}

/// Letreiro "Chathist" como no banner: "Chat" na cor do texto e "hist" na cor
/// de destaque.
/// Versão do Cargo.toml, ex.: "v0.3.0".
pub(crate) const VERSION: &str = "chathist v0.3.0";

pub(crate) fn wordmark(ui: &mut Ui, size: f32) -> Response {
    let mut job = egui::text::LayoutJob::default();
    for (part, color) in [("Chat", theme::text()), ("hist", theme::accent())] {
        job.append(
            part,
            0.0,
            egui::TextFormat {
                font_id: theme::display(size),
                color,
                ..Default::default()
            },
        );
    }
    ui.label(job)
}

/// Controle segmentado Sistema / Claro / Escuro, só com ícones e um destaque
/// que desliza até a opção ativa.
pub(crate) fn theme_switch(ui: &mut Ui, preference: &mut egui::ThemePreference) -> bool {
    use egui::ThemePreference as T;
    pub(crate) const OPTIONS: [(T, &str); 3] = [
        (T::System, "Seguir o sistema"),
        (T::Light, "Tema claro"),
        (T::Dark, "Tema escuro"),
    ];
    let seg = egui::vec2(32.0, 26.0);
    let pad = 3.0;
    let size = egui::vec2(seg.x * 3.0 + pad * 2.0, seg.y + pad * 2.0);
    let (outer, _) = ui.allocate_exact_size(size, Sense::hover());

    let painter = ui.painter();
    painter.rect(
        outer,
        10.0,
        theme::raised(),
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );

    let index = OPTIONS
        .iter()
        .position(|(v, _)| v == preference)
        .unwrap_or(0) as f32;
    let x = ui
        .ctx()
        .animate_value_with_time(egui::Id::unique("theme-switch"), index, 0.15);
    let slot =
        |i: f32| egui::Rect::from_min_size(outer.min + egui::vec2(pad + seg.x * i, pad), seg);
    ui.painter().rect_filled(slot(x), 7.0, theme::accent_soft());

    let mut changed = false;
    for (i, (value, hint)) in OPTIONS.into_iter().enumerate() {
        let rect = slot(i as f32);
        let response = ui
            .interact(rect, ui.scope_id().with(("theme", i)), Sense::click())
            .on_hover_text(hint)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let active = *preference == value;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, hint)
        });
        let color = if active {
            theme::accent()
        } else if response.hovered() {
            theme::text()
        } else {
            theme::faint()
        };
        // Fundo real atrás do ícone, para o recorte da lua não aparecer.
        let behind = if active {
            theme::raised().blend(theme::accent_soft())
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect.shrink(1.0), 7.0, theme::hover());
            theme::hover()
        } else {
            theme::raised()
        };
        theme_icon(ui.painter(), rect.center(), value, color, behind);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                7.0,
                Stroke::new(1.5, theme::accent()),
                StrokeKind::Inside,
            );
        }
        if response.clicked() && !active {
            *preference = value;
            changed = true;
        }
    }
    changed
}

pub(crate) fn theme_icon(
    painter: &egui::Painter,
    c: egui::Pos2,
    kind: egui::ThemePreference,
    color: Color32,
    behind: Color32,
) {
    use egui::{pos2, vec2};
    let stroke = Stroke::new(1.5, color);
    match kind {
        egui::ThemePreference::System => {
            let screen = egui::Rect::from_center_size(c - vec2(0.0, 1.5), vec2(14.0, 9.5));
            painter.rect_stroke(screen, 2.0, stroke, StrokeKind::Middle);
            painter.line_segment(
                [pos2(c.x - 3.5, c.y + 6.0), pos2(c.x + 3.5, c.y + 6.0)],
                stroke,
            );
            painter.line_segment([pos2(c.x, c.y + 3.5), pos2(c.x, c.y + 6.0)], stroke);
        }
        egui::ThemePreference::Light => {
            painter.circle_stroke(c, 3.3, stroke);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * 5.6, c + d * 7.4], stroke);
            }
        }
        egui::ThemePreference::Dark => {
            // Lua crescente: disco cheio menos um disco deslocado na cor de fundo.
            painter.circle_filled(c, 6.0, color);
            painter.circle_filled(c + vec2(3.2, -2.6), 5.0, behind);
        }
    }
}

pub(crate) fn help_button(ui: &mut Ui) -> Response {
    round_button(ui, "?", theme::display(15.0)).on_hover_text("Ajuda e atalhos (F1)")
}

/// Botão redondo de 32 px com um único glifo, usado no cabeçalho.
pub(crate) fn round_button(ui: &mut Ui, glyph: &str, font: egui::FontId) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = response.hovered();
    ui.painter().circle(
        rect.center(),
        14.0,
        if hovered {
            theme::hover()
        } else {
            theme::raised()
        },
        Stroke::new(1.0, theme::hairline()),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        font,
        if hovered { theme::text() } else { theme::dim() },
    );
    response
}

/// Abas Histórico / Essenciais: texto simples e um sublinhado na cor de
/// destaque, colado na borda de baixo do cabeçalho, que desliza até a ativa.
fn view_tabs(ui: &mut Ui, current: View) -> Option<View> {
    const TABS: [(View, &str, &str); 2] = [
        (View::History, "Histórico", "Suas conversas com os agentes"),
        (
            View::Essentials,
            "Essenciais",
            "MCPs e skills que valem a pena, com o comando de instalação",
        ),
    ];
    let header_bottom = ui.max_rect().bottom();
    let mut chosen = None;
    let mut rects = Vec::new();

    for (i, (view, label, hint)) in TABS.into_iter().enumerate() {
        if i > 0 {
            ui.add_space(6.0);
        }
        let active = current == view;
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), theme::ui(14.0), theme::text());
        let size = egui::vec2(galley.size().x + 24.0, 34.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let response = response
            .on_hover_text(hint)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, active, label));

        if response.hovered() && !active {
            ui.painter().rect_filled(rect, 7.0, theme::hover());
        }
        let color = if active {
            theme::text()
        } else if response.hovered() {
            theme::dim()
        } else {
            theme::faint()
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            theme::ui(14.0),
            color,
        );
        if response.clicked() && !active {
            chosen = Some(view);
        }
        rects.push(rect);
    }

    // Sublinhado animado sob a aba ativa.
    let index = TABS.iter().position(|(v, _, _)| *v == current).unwrap_or(0);
    let target = rects[index];
    let ctx = ui.ctx().clone();
    let left = ctx.animate_value_with_time(egui::Id::unique("view-tab-left"), target.left(), 0.18);
    let right =
        ctx.animate_value_with_time(egui::Id::unique("view-tab-right"), target.right(), 0.18);
    let bar = egui::Rect::from_min_max(
        egui::pos2(left + 10.0, header_bottom - 2.5),
        egui::pos2(right - 10.0, header_bottom),
    );
    ui.painter().rect_filled(bar, 2.0, theme::accent());
    chosen
}
