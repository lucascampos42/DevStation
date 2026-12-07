//! Barra de janela própria (sem moldura do sistema): arrastar, duplo clique
//! para maximizar, botões de minimizar/maximizar/fechar e bordas de resize.

use eframe::egui;
use egui::viewport::ResizeDirection;
use egui::{Rect, Sense, Stroke, Ui, ViewportCommand};

use crate::theme;

/// Área do cabeçalho que move a janela. Chamar antes dos widgets do cabeçalho.
pub(crate) fn drag_area(ui: &mut Ui, rect: Rect) {
    let response = ui.interact(
        rect,
        egui::Id::unique("devstation-titlebar"),
        Sense::click_and_drag(),
    );
    if response.double_clicked() {
        toggle_maximized(ui.ctx());
    } else if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

fn toggle_maximized(ctx: &egui::Context) {
    let value = !maximized(ctx);
    ctx.send_viewport_cmd(ViewportCommand::Maximized(value));
}

/// Fechar, maximizar e minimizar, da direita para a esquerda.
pub(crate) fn controls(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 2.0;
    let ctx = ui.ctx().clone();
    if button(ui, Glyph::Close, "Fechar").clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    let (glyph, hint) = if maximized(&ctx) {
        (Glyph::Restore, "Restaurar")
    } else {
        (Glyph::Maximize, "Maximizar")
    };
    if button(ui, glyph, hint).clicked() {
        toggle_maximized(&ctx);
    }
    if button(ui, Glyph::Minimize, "Minimizar").clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Close,
    Maximize,
    Restore,
    Minimize,
}

fn button(ui: &mut Ui, glyph: Glyph, hint: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(34.0, 28.0), Sense::click());
    let response = response.on_hover_text(hint);
    let hovered = response.hovered();
    if hovered {
        let fill = if glyph == Glyph::Close {
            theme::danger()
        } else {
            theme::hover()
        };
        ui.painter().rect_filled(rect, 7.0, fill);
    }
    let color = if hovered && glyph == Glyph::Close {
        egui::Color32::WHITE
    } else {
        theme::dim()
    };
    let stroke = Stroke::new(1.3, color);
    let c = rect.center();
    let p = ui.painter();
    match glyph {
        Glyph::Close => {
            let d = 4.5;
            p.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
            p.line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
        }
        Glyph::Maximize => {
            let r = Rect::from_center_size(c, egui::vec2(9.0, 9.0));
            p.rect_stroke(r, 1.5, stroke, egui::StrokeKind::Middle);
        }
        Glyph::Restore => {
            let back = Rect::from_center_size(c + egui::vec2(1.5, -1.5), egui::vec2(8.0, 8.0));
            let front = Rect::from_center_size(c + egui::vec2(-1.5, 1.5), egui::vec2(8.0, 8.0));
            p.rect_stroke(back, 1.5, stroke, egui::StrokeKind::Middle);
            p.rect_filled(front, 1.5, theme::panel());
            p.rect_stroke(front, 1.5, stroke, egui::StrokeKind::Middle);
        }
        Glyph::Minimize => {
            p.line_segment(
                [c + egui::vec2(-5.0, 0.0), c + egui::vec2(5.0, 0.0)],
                stroke,
            );
        }
    }
    response
}

/// Sem moldura, as bordas da janela não redimensionam sozinhas: detecta o
/// ponteiro perto delas e pede ao sistema para começar o resize.
pub(crate) fn resize_edges(ctx: &egui::Context) {
    if maximized(ctx) {
        return;
    }
    const EDGE: f32 = 6.0;
    let rect = ctx.input(|i| i.content_rect());
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let left = pos.x <= rect.left() + EDGE;
    let right = pos.x >= rect.right() - EDGE;
    let top = pos.y <= rect.top() + EDGE;
    let bottom = pos.y >= rect.bottom() - EDGE;
    let (dir, cursor) = match (left, right, top, bottom) {
        (true, _, true, _) => (
            ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNorthWest,
        ),
        (_, true, true, _) => (
            ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNorthEast,
        ),
        (true, _, _, true) => (
            ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeSouthWest,
        ),
        (_, true, _, true) => (
            ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeSouthEast,
        ),
        (true, ..) => (ResizeDirection::West, egui::CursorIcon::ResizeWest),
        (_, true, ..) => (ResizeDirection::East, egui::CursorIcon::ResizeEast),
        (_, _, true, _) => (ResizeDirection::North, egui::CursorIcon::ResizeNorth),
        (.., true) => (ResizeDirection::South, egui::CursorIcon::ResizeSouth),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}
