//! Peças visuais pequenas reaproveitadas pelos painéis.

use eframe::egui;
use egui::{Color32, RichText, Sense, Stroke, Ui};

use crate::theme;

/// Etiqueta arredondada com texto pequeno, na altura do texto.
pub(crate) fn pill(ui: &mut Ui, text: &str, color: Color32, fill: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::ui(11.5), color);
    let size = galley.size() + egui::vec2(20.0, 9.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

pub(crate) fn section_title(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::ui(11.0))
            .color(theme::faint()),
    );
    ui.add_space(6.0);
}

/// Pequena tecla visual para atalhos (ex.: `Ctrl+K`, `Esc`).
pub(crate) fn kbd_chip(ui: &mut Ui, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::mono(10.5), theme::dim());
    let size = galley.size() + egui::vec2(10.0, 5.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 5.0, theme::panel());
    painter.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, theme::hairline()),
        egui::StrokeKind::Inside,
    );
    painter.hline(
        (rect.left() + 3.0)..=(rect.right() - 3.0),
        rect.bottom() - 1.0,
        Stroke::new(1.5, theme::hairline()),
    );
    painter.galley(rect.center() - galley.size() / 2.0, galley, theme::dim());
}

/// Brilho sutil na aresta superior interna de cartões e modais.
pub(crate) fn specular_top(painter: &egui::Painter, rect: egui::Rect, radius: f32) {
    let inset = radius.max(4.0);
    if rect.width() <= inset * 2.0 {
        return;
    }
    painter.hline(
        (rect.left() + inset)..=(rect.right() - inset),
        rect.top() + 1.0,
        Stroke::new(1.0, theme::top_highlight()),
    );
}

/// Abas segmentadas: a ativa ganha fundo e texto forte.
pub(crate) fn tabs(ui: &mut Ui, labels: &[&str], current: &mut usize) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (index, label) in labels.iter().enumerate() {
            let active = *current == index;
            let text = RichText::new(*label)
                .font(theme::ui(12.5))
                .color(if active {
                    theme::text()
                } else {
                    theme::faint()
                });
            let button = egui::Button::new(text)
                .fill(theme::lit(
                    ui,
                    if active {
                        theme::hover()
                    } else {
                        Color32::TRANSPARENT
                    },
                ))
                .stroke(Stroke::NONE)
                .corner_radius(7)
                .min_size(egui::vec2(0.0, 28.0))
                .selected(active);
            if ui.add(button).clicked() {
                *current = index;
            }
        }
    });
    ui.add_space(6.0);
}

pub(crate) fn glow(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    blur: u8,
    color: Color32,
) {
    let shadow = egui::Shadow {
        offset: [0, 0],
        blur,
        spread: 1,
        color,
    };
    painter.add(shadow.as_shape(rect, radius));
}

/// Sombra que o cabeçalho e o menu lançam sobre o conteúdo.
pub(crate) fn edge_shadow(painter: &egui::Painter, rect: egui::Rect) {
    const REACH: f32 = 14.0;
    let (dark, clear) = (theme::shadow_color(0x16, 120), Color32::TRANSPARENT);
    let (a, b) = (rect.left_top(), rect.right_top());
    let c = rect.left_bottom();
    for [from, to, inward] in [
        [a, b, a + egui::vec2(0.0, REACH)],
        [a, c, a + egui::vec2(REACH, 0.0)],
    ] {
        let depth = inward - a;
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(from, dark);
        mesh.colored_vertex(to, dark);
        mesh.colored_vertex(to + depth, clear);
        mesh.colored_vertex(from + depth, clear);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);
    }
}

/// Cantos da própria borda na cor de destaque: `rect` e `radius` são os do painel.
pub(crate) fn brackets(painter: &egui::Painter, rect: egui::Rect, radius: f32) {
    const ARM: f32 = 8.0;
    let stroke = Stroke::new(1.5, theme::accent().gamma_multiply(0.8));
    for corner in [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ] {
        // O contorno inteiro, recortado em volta do canto: segue a mesma curva.
        let around = egui::Rect::from_center_size(corner, egui::Vec2::splat((radius + ARM) * 2.0));
        painter
            .with_clip_rect(around.intersect(painter.clip_rect()))
            .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    }
}

/// Painel com cantoneiras e controles na cor de destaque.
pub(crate) fn hud_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let shown = egui::Frame::new()
        .fill(theme::raised())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(12)
        .inner_margin(egui::Margin::same(20))
        .shadow(theme::shadow_card())
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Trilho preenchido na cor de destaque até o valor.
            ui.visuals_mut().slider_trailing_fill = true;
            ui.visuals_mut().selection.bg_fill = theme::accent();
            ui.visuals_mut().selection.stroke.color = theme::bg();
            add(ui)
        });
    brackets(ui.painter(), shown.response.rect, 12.0);
    shown.inner
}

pub(crate) fn outlined(text: &str) -> egui::Button<'_> {
    egui::Button::new(
        RichText::new(text)
            .font(theme::ui(12.5))
            .color(theme::text()),
    )
    .stroke(Stroke::new(1.0, theme::accent().gamma_multiply(0.4)))
    .corner_radius(8)
    .min_size(egui::vec2(0.0, 30.0))
}

pub(crate) fn primary(ui: &mut Ui, enabled: bool, text: &str) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).font(theme::ui(13.0)).color(theme::bg()))
            .fill(theme::lit(ui, theme::accent()))
            .corner_radius(8)
            .min_size(egui::vec2(0.0, 32.0)),
    )
    .clicked()
}

pub(crate) fn hint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::ui(12.5))
            .color(theme::dim()),
    );
}

/// Onda curta no ponto do clique, em qualquer elemento clicável (os que mostram
/// a mãozinha). Desenhada por cima de tudo, some em ~0,35 s.
pub(crate) fn click_ripple(ctx: &egui::Context) {
    // shortcut: o egui não expõe "reduced motion" do sistema; respeita a
    // animação global zerada (quem desliga animações no app também desliga a onda).
    if ctx.global_style().animation_time <= 0.0 {
        return;
    }
    const DURATION: f64 = 0.35;
    let id = egui::Id::unique("click-ripple");
    let now = ctx.input(|i| i.time);

    let clicked = ctx.input(|i| i.pointer.primary_clicked());
    let clickable = ctx.output(|o| o.cursor_icon) == egui::CursorIcon::PointingHand;
    if clicked
        && clickable
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
    {
        ctx.data_mut(|d| d.insert_temp(id, (pos, now)));
    }

    let Some((pos, start)) = ctx.data(|d| d.get_temp::<(egui::Pos2, f64)>(id)) else {
        return;
    };
    let t = ((now - start) / DURATION) as f32;
    if t >= 1.0 {
        ctx.data_mut(|d| d.remove::<(egui::Pos2, f64)>(id));
        return;
    }
    let ease = 1.0 - (1.0 - t).powi(3);
    let accent = theme::accent();
    let alpha = ((1.0 - t) * 90.0) as u8;
    let color = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("click-ripple-layer"),
    ));
    painter.circle_filled(pos, 4.0 + 14.0 * ease, color.gamma_multiply(0.5));
    painter.circle_stroke(pos, 4.0 + 18.0 * ease, Stroke::new(1.5, color));
    ctx.request_repaint();
}

/// Dispara uma varredura luminosa curta ao trocar de tema.
pub(crate) fn trigger_theme_sweep(ctx: &egui::Context) {
    if ctx.global_style().animation_time <= 0.0 {
        return;
    }
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("theme-sweep"), now));
    ctx.request_repaint();
}

/// Desenha a varredura futurista de troca de tema sobre a janela inteira.
pub(crate) fn theme_sweep(ctx: &egui::Context) {
    if ctx.global_style().animation_time <= 0.0 {
        return;
    }
    let id = egui::Id::unique("theme-sweep");
    let Some(start) = ctx.data(|d| d.get_temp::<f64>(id)) else {
        return;
    };
    const DURATION: f64 = 0.32;
    let now = ctx.input(|i| i.time);
    let t = ((now - start) / DURATION) as f32;
    if t >= 1.0 {
        ctx.data_mut(|d| d.remove::<f64>(id));
        return;
    }
    let ease = 1.0 - (1.0 - t).powi(3);
    let rect = ctx.input(|i| i.content_rect());
    let y = rect.top() + rect.height() * ease;
    let accent = theme::accent();
    let alpha = ((1.0 - t) * 140.0) as u8;
    let line_color = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
    let glow_color = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha / 4);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("theme-sweep-layer"),
    ));
    let band = egui::Rect::from_min_max(
        egui::pos2(rect.left(), (y - 28.0).max(rect.top())),
        egui::pos2(rect.right(), y),
    );
    painter.rect_filled(band, 0.0, glow_color);
    painter.hline(rect.x_range(), y, Stroke::new(2.0, line_color));
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Passar o ponteiro ou apertar muda a cor, nunca o tamanho nem o lugar.
    #[test]
    fn hover_changes_color_but_not_size() {
        type Make = fn(&mut Ui) -> egui::Response;
        let cases: [(&str, Make); 5] = [
            ("comum", |ui| ui.button("Aplicar")),
            ("contorno", |ui| ui.add(outlined("Aplicar"))),
            ("sem borda", |ui| {
                let fill = theme::lit(ui, theme::accent_soft());
                ui.add(egui::Button::new("Aplicar").fill(fill).stroke(Stroke::NONE))
            }),
            ("campo", |ui| {
                ui.add(egui::TextEdit::singleline(&mut String::from("texto")))
            }),
            ("lista", |ui| {
                egui::ComboBox::from_id_salt("lista")
                    .selected_text("Fixo")
                    .show_ui(ui, |_| {})
                    .response
            }),
        ];
        for light in [false, true] {
            for (name, make) in cases {
                let ctx = egui::Context::default();
                theme::apply_palette(&ctx, light);
                let frame = |events: Vec<egui::Event>| {
                    let input = egui::RawInput {
                        events,
                        ..Default::default()
                    };
                    let mut seen = None;
                    let mut output = ctx.run_ui(input, |ui| {
                        let response = make(ui);
                        // O que vem depois também não pode se mexer.
                        seen = Some((response.rect, ui.next_widget_position()));
                    });
                    output.textures_delta.clear();
                    (seen.unwrap(), format!("{:?}", output.shapes))
                };
                frame(Vec::new());
                let (still, before) = frame(Vec::new());
                let at = still.0.center();
                frame(vec![egui::Event::PointerMoved(at)]);
                std::thread::sleep(std::time::Duration::from_millis(5));
                let (hovered, after) = frame(Vec::new());
                assert_eq!(still, hovered, "{name}");
                assert_ne!(before, after, "{name} não reagiu");
                frame(vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                }]);
                assert_eq!(still, frame(Vec::new()).0, "{name} apertado");
            }
        }
        theme::apply_palette(&egui::Context::default(), false);
    }
}
