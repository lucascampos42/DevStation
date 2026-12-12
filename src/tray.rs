//! Ícone na bandeja (StatusNotifierItem), para reabrir ou sair com a janela
//! fechada. No GNOME aparece com a extensão AppIndicator.

use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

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

/// Um por executável: um binário recompilado abre a própria janela em vez de
/// chamar a versão antiga que ficou na bandeja.
fn socket() -> Option<PathBuf> {
    let inode = std::env::current_exe().ok()?.metadata().ok()?.ino();
    let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(dir).join(format!("devstation-{inode}.sock")))
}

/// `true` se o app já estava rodando; a janela dele é reaberta.
pub(crate) fn open_running() -> bool {
    socket().is_some_and(|path| UnixStream::connect(path).is_ok())
}

/// Cada conexão é um pedido para abrir a janela.
fn listen(tx: Sender<Event>, ctx: egui::Context) {
    let Some(path) = socket() else {
        return;
    };
    // Sobra de uma execução anterior: `open_running` já viu que ninguém atende.
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(path) else {
        return;
    };
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stream.is_err() || tx.send(Event::Open).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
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
            tx: tx.clone(),
            ctx: ctx.clone(),
        }
        .spawn()
        .ok()?;
        listen(tx, ctx.clone());
        Some(Self {
            _handle: handle,
            rx,
        })
    }

    pub(crate) fn poll(&self) -> Option<Event> {
        self.rx.try_recv().ok()
    }

    /// Espera um pouco por uma ordem; serve de ritmo enquanto não há janela.
    pub(crate) fn wait(&self) -> Option<Event> {
        self.rx.recv_timeout(Duration::from_secs(1)).ok()
    }
}
