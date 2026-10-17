//! Cores específicas do histórico: uma por fonte de conversas e outra por papel
//! da mensagem. Ficam aqui, não no tema geral do DevStation.

use eframe::egui::Color32;

use crate::modules::history::model::{Role, Source};
use crate::theme;

pub(crate) fn source_color(source: Source) -> Color32 {
    let color = match source {
        Source::OpenCode => Color32::from_rgb(0x7f, 0xb6, 0x9b),
        Source::Claude => Color32::from_rgb(0xd0, 0x8b, 0x6a),
        Source::Codex => Color32::from_rgb(0x74, 0xb3, 0xb8),
        Source::Antigravity => Color32::from_rgb(0xa5, 0x94, 0xd6),
        Source::AntigravityIde => Color32::from_rgb(0x89, 0xa9, 0xcc),
        Source::Goose => Color32::from_rgb(0xd8, 0xc0, 0x84),
    };
    if theme::is_light() {
        darken(color)
    } else {
        color
    }
}

/// As cores são pensadas para fundo escuro; escurece para continuar legível no
/// branco.
fn darken(color: Color32) -> Color32 {
    let scale = |channel: u8| (channel as f32 * 0.62) as u8;
    Color32::from_rgb(scale(color.r()), scale(color.g()), scale(color.b()))
}

pub(crate) fn role_color(role: Role) -> Color32 {
    match role {
        Role::User => theme::accent(),
        Role::Assistant => theme::dim(),
        Role::System => theme::faint(),
        Role::Tool => theme::faint(),
        Role::Other => theme::dim(),
    }
}
