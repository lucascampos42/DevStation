//! Integração com o desktop Linux. No Wayland o ícone da janela vem do
//! arquivo `.desktop` cujo nome bate com o app_id, não de `with_icon`; por
//! isso o app instala ícone e atalho na pasta do usuário ao abrir.

use std::path::PathBuf;
use std::sync::OnceLock;

const ICONS: [(u32, &[u8]); 4] = [
    (
        48,
        include_bytes!("../assets/icons/hicolor/48x48/apps/devstation.png"),
    ),
    (
        128,
        include_bytes!("../assets/icons/hicolor/128x128/apps/devstation.png"),
    ),
    (
        256,
        include_bytes!("../assets/icons/hicolor/256x256/apps/devstation.png"),
    ),
    (
        512,
        include_bytes!("../assets/icons/hicolor/512x512/apps/devstation.png"),
    ),
];
const DESKTOP: &str = include_str!("../packaging/linux/devstation.desktop");

const MARK: &str = "X-DevStation-Auto=true";

static ICON: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Caminho absoluto do ícone, para notificações (não depende do cache de temas).
pub(crate) fn icon_path() -> Option<&'static PathBuf> {
    ICON.get().and_then(Option::as_ref)
}

pub(crate) fn install() {
    ICON.get_or_init(|| install_files().ok());
}

fn install_files() -> std::io::Result<PathBuf> {
    let data = directories::BaseDirs::new()
        .ok_or_else(|| std::io::Error::other("sem pasta do usuário"))?
        .data_dir()
        .to_path_buf();
    let mut main = None;
    for (size, bytes) in ICONS {
        let path = data.join(format!("icons/hicolor/{size}x{size}/apps/devstation.png"));
        write_if_changed(&path, bytes)?;
        if size == 256 {
            main = Some(path);
        }
    }
    // Atalho gerado aqui leva a marca MARK e acompanha o binário atual; um
    // instalado pelo install.sh (sem a marca) nunca é tocado.
    let desktop = data.join("applications/devstation.desktop");
    let ours = std::fs::read_to_string(&desktop).map_or(true, |text| text.contains(MARK));
    if ours {
        let exe = std::env::current_exe()?;
        let text = DESKTOP.replace("Exec=devstation", &format!("Exec=\"{}\"", exe.display()))
            + MARK
            + "\n";
        write_if_changed(&desktop, text.as_bytes())?;
    }
    main.ok_or_else(|| std::io::Error::other("sem ícone"))
}

fn write_if_changed(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)
}
