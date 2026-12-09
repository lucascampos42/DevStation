mod alerts;
mod app;
#[cfg(target_os = "linux")]
mod desktop;
mod format;
mod modules;
mod proc;
mod settings;
mod theme;
#[cfg(target_os = "linux")]
mod tray;
mod ui;
mod update;

use eframe::egui;

fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    desktop::install();
    let settings = settings::Settings::load();
    let theme = app::theme_preference(&settings.theme);
    let size = settings.window.unwrap_or([1280.0, 820.0]);

    // Mesmo nome do arquivo .desktop, para o Wayland achar o ícone.
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_min_inner_size([900.0, 600.0])
        .with_title("DevStation")
        .with_app_id("devstation")
        // Sem moldura do sistema: o cabeçalho do app vira a barra da janela.
        .with_decorations(settings.system_titlebar);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!(
        "../assets/icons/hicolor/256x256/apps/devstation.png"
    )) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DevStation",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            cc.egui_ctx.set_theme(theme);
            theme::set_accent(&settings.accent);
            theme::apply_palette(&cc.egui_ctx, theme::resolve(&cc.egui_ctx, theme));
            Ok(Box::new(app::App::new(&cc.egui_ctx, settings)))
        }),
    )
}
