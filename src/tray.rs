//! Ícone na bandeja (StatusNotifierItem), para reabrir ou sair com a janela
//! minimizada. No GNOME aparece com a extensão AppIndicator.

use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use ksni::blocking::TrayMethods;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Event {
    Open,
    Quit,
}

struct DevTray {
    tx: Sender<Event>,
    ctx: egui::Context,
}

impl DevTray {
    fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        // A janela minimizada pode estar parada; acorda para ler o evento.
        self.ctx.request_repaint();
    }
}

impl ksni::Tray for DevTray {
    fn id(&self) -> String {
        "devstation".into()
    }
    fn title(&self) -> String {
        "DevStation".into()
    }
    fn icon_name(&self) -> String {
        "devstation".into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!(
            "../assets/icons/hicolor/48x48/apps/devstation.png"
        )) else {
            return Vec::new();
        };
        let mut data = icon.rgba;
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel.rotate_right(1); // RGBA -> ARGB, o formato do protocolo
        }
        vec![ksni::Icon {
            width: icon.width as i32,
            height: icon.height as i32,
            data,
        }]
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Event::Open);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: "Abrir DevStation".into(),
                activate: Box::new(|this: &mut Self| this.send(Event::Open)),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: "Sair".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self| this.send(Event::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Mantém o ícone vivo enquanto existir; `None` se não houver bandeja.
pub(crate) struct Tray {
    _handle: ksni::blocking::Handle<DevTray>,
    rx: Receiver<Event>,
}

impl Tray {
    pub(crate) fn spawn(ctx: &egui::Context) -> Option<Self> {
        let (tx, rx) = channel();
        let handle = DevTray {
            tx,
            ctx: ctx.clone(),
        }
        .spawn()
        .ok()?;
        Some(Self {
            _handle: handle,
            rx,
        })
    }

    pub(crate) fn poll(&self) -> Option<Event> {
        self.rx.try_recv().ok()
    }
}
