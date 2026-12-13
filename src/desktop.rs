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
    // instalado pelo install.sh (sem a marca) nunca é tocado. A versão de
    // desenvolvimento (`cargo run`) também não toma o atalho de uma já instalada.
    let desktop = data.join("applications/devstation.desktop");
    let old = std::fs::read_to_string(&desktop).ok();
    let ours = old.as_ref().is_none_or(|text| text.contains(MARK));
    if ours && (old.is_none() || !cfg!(debug_assertions)) {
        let exe = std::env::current_exe()?;
        write_if_changed(&desktop, shortcut(&exe, old.as_deref()).as_bytes())?;
    }
    main.ok_or_else(|| std::io::Error::other("sem ícone"))
}

/// Atalho apontando para `exe`. Mantém a placa escolhida na aba GPU
/// (`env DRI_PRIME=...`), que de outro jeito sumiria a cada abertura.
fn shortcut(exe: &std::path::Path, old: Option<&str>) -> String {
    let prime = old
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("Exec=env DRI_PRIME="))
        })
        .and_then(|rest| rest.split_whitespace().next())
        .map_or_else(String::new, |value| format!("env DRI_PRIME={value} "));
    let mut text = DESKTOP.replace(
        "Exec=devstation",
        &format!("Exec={prime}\"{}\"", exe.display()),
    ) + MARK
        + "\n";
    if !prime.is_empty() {
        text.push_str("X-DevStation-Gpu=true\n");
    }
    text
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_chosen_gpu_when_rewriting() {
        let exe = std::path::Path::new("/opt/ds/devstation");
        let plain = shortcut(exe, None);
        assert!(plain.contains("Exec=\"/opt/ds/devstation\""));
        let pinned = shortcut(
            exe,
            Some("[Desktop Entry]\nExec=env DRI_PRIME=pci-0000_26_00_0 \"/old/devstation\"\n"),
        );
        assert!(pinned.contains("Exec=env DRI_PRIME=pci-0000_26_00_0 \"/opt/ds/devstation\""));
        assert!(!pinned.contains("/old/"));
    }
}
