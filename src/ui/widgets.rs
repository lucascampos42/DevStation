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
                .fill(if active {
                    theme::hover()
                } else {
                    Color32::TRANSPARENT
                })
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
