use std::sync::atomic::{AtomicBool, Ordering};

use egui::style::ScrollStyle;
use egui::{
    Color32, Context, FontData, FontFamily, FontId, FontInsert, FontPriority, InsertFontFamily,
    Stroke, TextStyle, Theme, ThemePreference, Visuals,
};

const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x0c, 0x0d, 0x12),
    panel: Color32::from_rgb(0x09, 0x0a, 0x0e),
    raised: Color32::from_rgb(0x16, 0x18, 0x20),
    hover: Color32::from_rgb(0x23, 0x27, 0x33),
    hairline: Color32::from_rgb(0x28, 0x2c, 0x38),
    text: Color32::from_rgb(0xec, 0xee, 0xf2),
    dim: Color32::from_rgb(0x9c, 0xa3, 0xaf),
    // ≥ 5:1 sobre `panel` e `bg`: o texto pequeno precisa passar no AA.
    faint: Color32::from_rgb(0x82, 0x8a, 0x98),
    warn: Color32::from_rgb(0xfb, 0xbf, 0x24),
    danger: Color32::from_rgb(0xf0, 0x71, 0x6a),
};

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xf4, 0xf5, 0xf7),
    panel: Color32::from_rgb(0xec, 0xee, 0xf2),
    raised: Color32::from_rgb(0xff, 0xff, 0xff),
    hover: Color32::from_rgb(0xdf, 0xe3, 0xec),
    hairline: Color32::from_rgb(0xd9, 0xdb, 0xe2),
    text: Color32::from_rgb(0x19, 0x1b, 0x22),
    dim: Color32::from_rgb(0x4e, 0x55, 0x61),
    faint: Color32::from_rgb(0x5f, 0x66, 0x73),
    warn: Color32::from_rgb(0xb4, 0x53, 0x09),
    danger: Color32::from_rgb(0xc1, 0x40, 0x3a),
};

struct Palette {
    bg: Color32,
    panel: Color32,
    raised: Color32,
    hover: Color32,
    hairline: Color32,
    text: Color32,
    dim: Color32,
    faint: Color32,
    warn: Color32,
    danger: Color32,
}

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);
static HAS_DISPLAY: AtomicBool = AtomicBool::new(false);

fn palette() -> &'static Palette {
    if LIGHT_MODE.load(Ordering::Relaxed) {
        &LIGHT
    } else {
        &DARK
    }
}

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

pub fn bg() -> Color32 {
    palette().bg
}
pub fn panel() -> Color32 {
    palette().panel
}
pub fn raised() -> Color32 {
    palette().raised
}
pub fn hover() -> Color32 {
    palette().hover
}
pub fn hairline() -> Color32 {
    palette().hairline
}
pub fn text() -> Color32 {
    palette().text
}
pub fn dim() -> Color32 {
    palette().dim
}
pub fn faint() -> Color32 {
    palette().faint
}
/// Cores de destaque: (chave, nome, no escuro, no claro). O tom claro é mais
/// fechado para o texto pequeno manter contraste sobre fundo branco.
pub const ACCENTS: [(&str, &str, Color32, Color32); 5] = [
    (
        "blue",
        "Azul",
        Color32::from_rgb(0x7c, 0x9c, 0xff),
        Color32::from_rgb(0x3d, 0x63, 0xdd),
    ),
    (
        "green",
        "Verde",
        Color32::from_rgb(0x4a, 0xde, 0x80),
        Color32::from_rgb(0x15, 0x80, 0x3d),
    ),
    (
        "amber",
        "Âmbar",
        Color32::from_rgb(0xfb, 0xbf, 0x24),
        Color32::from_rgb(0xb4, 0x53, 0x09),
    ),
    (
        "purple",
        "Roxo",
        Color32::from_rgb(0xa7, 0x8b, 0xfa),
        Color32::from_rgb(0x7c, 0x3a, 0xed),
    ),
    (
        "pink",
        "Rosa",
        Color32::from_rgb(0xf4, 0x72, 0xb6),
        Color32::from_rgb(0xdb, 0x27, 0x77),
    ),
];

static ACCENT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Escolhe a cor de destaque pela chave; chave desconhecida volta ao azul.
/// Depois, chame `apply_palette` para seleção e links acompanharem.
pub fn set_accent(key: &str) {
    let index = ACCENTS.iter().position(|a| a.0 == key).unwrap_or(0);
    ACCENT.store(index, Ordering::Relaxed);
}

pub fn accent_key() -> &'static str {
    ACCENTS[ACCENT.load(Ordering::Relaxed)].0
}

pub fn accent() -> Color32 {
    let (_, _, dark, light) = ACCENTS[ACCENT.load(Ordering::Relaxed)];
    if is_light() { light } else { dark }
}

pub fn accent_soft() -> Color32 {
    let a = accent();
    Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), if is_light() { 0x1a } else { 0x2e })
}
pub fn warn() -> Color32 {
    palette().warn
}
pub fn danger() -> Color32 {
    palette().danger
}
pub fn top_highlight() -> Color32 {
    if is_light() {
        Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 200)
    } else {
        Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 18)
    }
}

/// Sombra de cartão: perto da superfície.
pub fn shadow_card() -> egui::Shadow {
    egui::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: shadow_color(0x1c, 110),
    }
}

/// Sombra do que flutua sobre a tela, como os modais.
pub fn shadow_float() -> egui::Shadow {
    egui::Shadow {
        offset: [0, 14],
        blur: 44,
        spread: 2,
        color: shadow_color(0x38, 170),
    }
}

/// No claro a sombra puxa para o azul-cinza do fundo; preto puro sujaria.
pub fn shadow_color(light: u8, dark: u8) -> Color32 {
    if is_light() {
        Color32::from_rgba_unmultiplied(0x1f, 0x29, 0x44, light)
    } else {
        Color32::from_black_alpha(dark)
    }
}

/// Cor de fundo do próximo botão de `ui`, reagindo ao ponteiro. `Button::fill`
/// desliga o realce do egui; aqui só a cor muda, nunca o tamanho.
pub fn lit(ui: &egui::Ui, fill: Color32) -> Color32 {
    // O egui também decide o estado pela resposta do quadro anterior.
    let strength = match ui.ctx().read_response(ui.next_auto_id()) {
        Some(last) if last.is_pointer_button_down_on() => 0.18,
        Some(last) if last.hovered() || last.has_focus() => 0.10,
        _ => return fill,
    };
    fill.blend(text().gamma_multiply(strength))
}

pub fn ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn display(size: f32) -> FontId {
    let family = if HAS_DISPLAY.load(Ordering::Relaxed) {
        FontFamily::Name("display".into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(size, family)
}

/// Resolves the user's preference into the concrete light/dark choice.
pub fn resolve(ctx: &Context, preference: ThemePreference) -> bool {
    match preference {
        ThemePreference::Light => true,
        ThemePreference::Dark => false,
        ThemePreference::System => match ctx.system_theme() {
            Some(theme) => theme == Theme::Light,
            // winit has no theme on most Linux desktops; ask GNOME once.
            None => system_is_light(),
        },
    }
}

#[cfg(target_os = "linux")]
fn system_is_light() -> bool {
    let read = |key: &str| {
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", key])
            .output()
            .ok()
            .map(|out| String::from_utf8_lossy(&out.stdout).to_lowercase())
    };
    if let Some(scheme) = read("color-scheme") {
        if scheme.contains("dark") {
            return false;
        }
        if scheme.contains("light") {
            return true;
        }
    }
    read("gtk-theme")
        .map(|theme| !theme.contains("dark"))
        .unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
fn system_is_light() -> bool {
    false
}

/// Usa as fontes do próprio sistema (Linux, macOS ou Windows) quando existem;
/// sem elas, o app cai nas fontes embutidas do egui e continua abrindo.
pub fn apply(ctx: &Context) {
    let has_display = insert_font(
        ctx,
        "display",
        &[
            "/usr/share/fonts/TTF/Inter-SemiBold.ttf",
            "/usr/share/fonts/inter/Inter-SemiBold.ttf",
            "/usr/share/fonts/TTF/OpenSans-SemiBold.ttf",
            "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "C:/Windows/Fonts/seguisb.ttf",
        ],
        FontFamily::Name("display".into()),
    );
    HAS_DISPLAY.store(has_display, Ordering::Relaxed);

    insert_font(
        ctx,
        "ui-sans",
        &[
            "/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf",
            "/usr/share/fonts/TTF/Inter-Regular.ttf",
            "/usr/share/fonts/inter/Inter-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "C:/Windows/Fonts/segoeui.ttf",
        ],
        FontFamily::Proportional,
    );
    insert_font(
        ctx,
        "ui-mono",
        &[
            "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
            "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/System/Library/Fonts/SFNSMono.ttf",
            "/System/Library/Fonts/Menlo.ttc",
            "C:/Windows/Fonts/CascadiaMono.ttf",
            "C:/Windows/Fonts/consola.ttf",
        ],
        FontFamily::Monospace,
    );
}

/// Applies the light or dark palette to the active egui styles.
pub fn apply_palette(ctx: &Context, light: bool) {
    LIGHT_MODE.store(light, Ordering::Relaxed);

    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, display(24.0)),
            (TextStyle::Body, ui(15.0)),
            (TextStyle::Button, ui(13.5)),
            (TextStyle::Small, ui(12.0)),
            (TextStyle::Monospace, mono(12.5)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.scroll = ScrollStyle::thin();
        style.animation_time = 0.15;

        let mut visuals = if light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        visuals.override_text_color = Some(text());
        visuals.panel_fill = bg();
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        visuals.window_fill = raised();
        visuals.window_stroke = Stroke::new(1.0, hairline());
        visuals.window_corner_radius = 16.into();
        visuals.window_shadow = shadow_float();
        visuals.popup_shadow = egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: shadow_color(0x28, 120),
        };
        visuals.menu_corner_radius = 12.into();
        visuals.extreme_bg_color = panel();
        visuals.faint_bg_color = raised();
        visuals.hyperlink_color = accent();
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
            accent().r(),
            accent().g(),
            accent().b(),
            if light { 40 } else { 60 },
        );
        visuals.selection.stroke = Stroke::new(1.0, accent());

        // A borda tem a mesma largura em todos os estados: o egui desconta a
        // diferença do espaço interno, e o botão encolheria sob o ponteiro.
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = panel();
        widgets.noninteractive.weak_bg_fill = panel();
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, hairline());
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, dim());
        widgets.noninteractive.corner_radius = 10.into();

        widgets.inactive.bg_fill = raised();
        widgets.inactive.weak_bg_fill = raised();
        widgets.inactive.bg_stroke = Stroke::new(1.0, hairline());
        widgets.inactive.fg_stroke = Stroke::new(1.0, text());
        widgets.inactive.corner_radius = 10.into();

        for widget in [&mut widgets.hovered, &mut widgets.active] {
            widget.bg_fill = hover();
            widget.weak_bg_fill = hover();
            widget.bg_stroke = Stroke::new(1.0, accent().gamma_multiply(0.45));
            widget.fg_stroke = Stroke::new(1.0, text());
            widget.corner_radius = 10.into();
        }

        widgets.open.bg_fill = hover();
        widgets.open.weak_bg_fill = hover();
        widgets.open.bg_stroke = Stroke::new(1.0, hairline());
        widgets.open.fg_stroke = Stroke::new(1.0, text());
        widgets.open.corner_radius = 10.into();

        style.visuals = visuals;
    });
}

fn insert_font(ctx: &Context, name: &str, candidates: &[&str], family: FontFamily) -> bool {
    for path in candidates {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        ctx.add_font(FontInsert {
            name: name.to_string(),
            data: FontData::from_owned(bytes),
            families: vec![InsertFontFamily {
                family,
                priority: FontPriority::Highest,
            }],
        });
        return true;
    }
    false
}
