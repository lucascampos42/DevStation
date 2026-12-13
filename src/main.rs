// No Windows, sem isto, o app abre com uma janela de console atrás.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod alerts;
mod app;
#[cfg(target_os = "linux")]
mod desktop;
mod format;
mod modules;
mod proc;
mod settings;
mod single;
mod theme;
#[cfg(target_os = "linux")]
mod tray;
mod ui;
mod update;

use std::cell::RefCell;
use std::rc::Rc;

use eframe::egui;

fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    {
        if tray::open_running() {
            return Ok(());
        }
        desktop::install();
    }
    let Some(_guard) = single::acquire() else {
        eprintln!("DevStation já está aberto.");
        return Ok(());
    };
    let app = Rc::new(RefCell::new(None::<app::App>));
    // O Wayland não esconde janela: para ir à bandeja ela é encerrada, e ao
    // reabrir nasce outra com o mesmo app e o mesmo contexto do egui.
    loop {
        let (ctx, settings) = match &*app.borrow() {
            Some(app) => (Some(app.ctx.clone()), app.saved.clone()),
            None => (None, settings::Settings::load()),
        };
        let shared = app.clone();
        eframe::run_native_ext(
            "DevStation",
            options(&settings),
            ctx,
            Box::new(move |cc| {
                if shared.borrow().is_none() {
                    let theme = app::theme_preference(&settings.theme);
                    theme::apply(&cc.egui_ctx);
                    cc.egui_ctx.set_theme(theme);
                    theme::set_accent(&settings.accent);
                    theme::apply_palette(&cc.egui_ctx, theme::resolve(&cc.egui_ctx, theme));
                    *shared.borrow_mut() = Some(app::App::new(&cc.egui_ctx, settings));
                }
                Ok(Box::new(Window(shared)))
            }),
        )?;
        if !app
            .borrow_mut()
            .as_mut()
            .is_some_and(app::App::wait_in_tray)
        {
            return Ok(());
        }
    }
}

/// A janela da vez; o app vive fora dela.
struct Window(Rc<RefCell<Option<app::App>>>);

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(app) = &mut *self.0.borrow_mut() {
            app.logic(ctx, frame);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if let Some(app) = &mut *self.0.borrow_mut() {
            app.ui(ui, frame);
        }
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        if let Some(app) = &mut *self.0.borrow_mut() {
            app.output_hook(ctx, output);
        }
    }
}

fn options(settings: &settings::Settings) -> eframe::NativeOptions {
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

    eframe::NativeOptions {
        viewport,
        ..Default::default()
    }
}
