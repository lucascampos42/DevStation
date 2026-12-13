//! Peças visuais pequenas reaproveitadas pelos painéis.

use eframe::egui;
use egui::{Color32, Response, RichText, Sense, Stroke, StrokeKind, Ui};

use crate::theme;

/// Nome da tecla de comando como o sistema mostra: ⌘ no macOS, Ctrl no resto.
pub(crate) const CMD_KEY: &str = if cfg!(target_os = "macos") {
    "⌘"
} else {
    "Ctrl"
};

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

pub(crate) fn keycap(ui: &mut Ui, key: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(key.to_string(), theme::mono(11.5), theme::text());
    let size = egui::vec2(galley.size().x + 12.0, 22.0).max(egui::vec2(22.0, 22.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        5.0,
        theme::bg(),
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, theme::text());
}

pub(crate) fn trash_button(ui: &mut Ui) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 24.0), Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, theme::hover());
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    trash_glyph(ui, rect, theme::danger());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, "Mover para a lixeira")
    });
    response
}

pub(crate) fn trash_glyph(ui: &Ui, rect: egui::Rect, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    let center = rect.center();
    let top = center.y - 4.5;
    let bottom = center.y + 6.5;

    ui.painter().line_segment(
        [
            egui::pos2(center.x - 6.0, top),
            egui::pos2(center.x + 6.0, top),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            egui::pos2(center.x - 2.5, top - 2.0),
            egui::pos2(center.x + 2.5, top - 2.0),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            egui::pos2(center.x - 4.8, top + 1.5),
            egui::pos2(center.x - 3.8, bottom),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            egui::pos2(center.x + 4.8, top + 1.5),
            egui::pos2(center.x + 3.8, bottom),
        ],
        stroke,
    );
    ui.painter().line_segment(
        [
            egui::pos2(center.x - 3.8, bottom),
            egui::pos2(center.x + 3.8, bottom),
        ],
        stroke,
    );
    for offset in [-1.7, 1.7] {
        ui.painter().line_segment(
            [
                egui::pos2(center.x + offset, top + 3.0),
                egui::pos2(center.x + offset * 0.75, bottom - 1.5),
            ],
            stroke,
        );
    }
}

pub(crate) fn checkbox(ui: &mut Ui, checked: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, true, checked, "Selecionar conversa")
    });
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            4.0,
            Stroke::new(1.5, theme::accent()),
            StrokeKind::Outside,
        );
    }
    let stroke_color = if checked {
        theme::accent()
    } else {
        theme::faint()
    };
    ui.painter().rect(
        rect,
        3.0,
        if checked {
            theme::accent()
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(1.0, stroke_color),
        StrokeKind::Inside,
    );
    if checked {
        let center = rect.center();
        ui.painter().add(egui::Shape::line(
            vec![
                egui::pos2(rect.left() + 3.5, center.y),
                egui::pos2(center.x - 1.0, rect.bottom() - 3.5),
                egui::pos2(rect.right() - 3.0, rect.top() + 3.5),
            ],
            Stroke::new(1.6, theme::bg()),
        ));
    }
    response
}
