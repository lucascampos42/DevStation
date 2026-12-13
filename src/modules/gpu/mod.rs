//! GPU por aplicativo: lista os apps do menu e grava, na pasta do usuário, uma
//! cópia do atalho com `DRI_PRIME` apontando para a placa escolhida. A escolha
//! fica salva no próprio atalho, então vale no menu, na dock e aqui.

use std::path::{Path, PathBuf};

use crate::proc;

mod ui;

/// Marca dos atalhos que este módulo grava; só esses ele apaga.
const MARK: &str = "X-DevStation-Gpu=true";

#[derive(Clone)]
pub(crate) struct Card {
    /// Endereço PCI, como `0000:26:00.0`.
    pub(crate) pci: String,
    pub(crate) name: String,
    /// Placa em que o sistema subiu; é a que os apps usam sem `DRI_PRIME`.
    pub(crate) default: bool,
}

#[derive(Clone)]
pub(crate) struct App {
    /// Nome do arquivo, como `firefox.desktop`.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) exec: String,
    /// Endereço PCI da placa escolhida, se o atalho fixa uma.
    pub(crate) gpu: Option<String>,
}

#[derive(Default)]
pub(crate) struct Gpu {
    cards: Vec<Card>,
    apps: Vec<App>,
    loaded: bool,
    pub(crate) filter: String,
    message: Option<String>,
}

impl Gpu {
    pub(crate) fn refresh(&mut self) {
        self.cards = cards();
        self.apps = apps(&dirs());
        self.loaded = true;
    }

    /// Grava ou apaga o atalho do usuário e relê a lista.
    fn choose(&mut self, id: &str, pci: Option<&str>) {
        self.message = Some(match set_gpu(&dirs(), id, pci) {
            Ok(()) => "Salvo. Vale na próxima vez que o app abrir.".to_string(),
            Err(err) => format!("Falha: {err:#}"),
        });
        self.refresh();
    }

    fn launch(&mut self, app: &App, pci: Option<&str>) {
        let argv = exec_argv(&strip_gpu(&app.exec));
        let Some((program, args)) = argv.split_first() else {
            return;
        };
        let mut cmd = std::process::Command::new(program);
        cmd.args(args);
        if let Some(pci) = pci {
            cmd.env("DRI_PRIME", prime(pci));
        }
        self.message = Some(match cmd.spawn() {
            Ok(child) => {
                proc::reap(child);
                format!("{} aberto", app.name)
            }
            Err(err) => format!("Falha ao abrir {}: {err}", app.name),
        });
    }
}

/// Pastas de atalhos: a do usuário primeiro, porque ela vence a do sistema.
fn dirs() -> Vec<PathBuf> {
    let mut list = Vec::new();
    if let Some(base) = directories::BaseDirs::new() {
        list.push(base.data_dir().join("applications"));
    }
    list.push(PathBuf::from("/usr/local/share/applications"));
    list.push(PathBuf::from("/usr/share/applications"));
    list
}

fn cards() -> Vec<Card> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let mut list: Vec<Card> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        .filter_map(|e| {
            let device = std::fs::canonicalize(e.path().join("device")).ok()?;
            let pci = device.file_name()?.to_string_lossy().to_string();
            let default =
                std::fs::read_to_string(device.join("boot_vga")).is_ok_and(|v| v.trim() == "1");
            let name = proc::run("lspci", &["-mm", "-s", &pci])
                .ok()
                .and_then(|line| lspci_name(&line))
                .unwrap_or_else(|| pci.clone());
            Some(Card { pci, name, default })
        })
        .collect();
    list.sort_by(|a, b| b.default.cmp(&a.default).then(a.pci.cmp(&b.pci)));
    list
}

/// Do `lspci -mm`, o modelo entre colchetes (`Radeon RX 9050 / 9060 XT`) ou o campo inteiro.
fn lspci_name(line: &str) -> Option<String> {
    let device = line.split('"').nth(5)?;
    let short = device
        .rsplit_once('[')
        .and_then(|(_, rest)| rest.strip_suffix(']'))
        .unwrap_or(device);
    Some(short.to_string())
}

/// `0000:26:00.0` vira `pci-0000_26_00_0`, o formato que o Mesa aceita.
fn prime(pci: &str) -> String {
    format!("pci-{}", pci.replace([':', '.'], "_"))
}

fn apps(dirs: &[PathBuf]) -> Vec<App> {
    let mut seen = std::collections::HashSet::new();
    let mut list = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().to_string();
            if !id.ends_with(".desktop") || !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            if let Some(app) = parse(&id, &text) {
                list.push(app);
            }
        }
    }
    list.sort_by_key(|app| app.name.to_lowercase());
    list
}

/// Lê o grupo `[Desktop Entry]`; ignora o que o menu não mostra.
fn parse(id: &str, text: &str) -> Option<App> {
    let (mut name, mut exec) = (None, None);
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        match line.split_once('=') {
            Some(("Name", v)) => name = Some(v.to_string()),
            Some(("Exec", v)) => exec = Some(v.to_string()),
            Some(("NoDisplay" | "Hidden", "true")) => return None,
            Some(("Type", v)) if v != "Application" => return None,
            _ => {}
        }
    }
    let exec = exec?;
    let gpu = exec_gpu(&exec);
    Some(App {
        id: id.to_string(),
        name: name?,
        exec,
        gpu,
    })
}

/// Placa fixada no Exec (`env DRI_PRIME=pci-0000_26_00_0 ...`), de volta ao formato PCI.
fn exec_gpu(exec: &str) -> Option<String> {
    let value = exec
        .strip_prefix("env ")?
        .split_whitespace()
        .find_map(|part| part.strip_prefix("DRI_PRIME=pci-"))?;
    // pci-0000_26_00_0 -> 0000:26:00.0
    let mut parts = value.splitn(4, '_');
    Some(format!(
        "{}:{}:{}.{}",
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?
    ))
}

/// Tira o `env DRI_PRIME=...` do começo e o `--render-node-override=` dos apps
/// Electron, que prenderia o app na placa antiga.
fn strip_gpu(exec: &str) -> String {
    let exec = match exec.strip_prefix("env ").map(|rest| rest.split_once(' ')) {
        Some(Some((first, tail))) if first.starts_with("DRI_PRIME=") => tail,
        _ => exec,
    };
    exec.split(' ')
        .filter(|part| !part.starts_with("--render-node-override="))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Argumentos do Exec sem os códigos de campo (`%u`, `%F`...).
// shortcut: separa só por espaço e aspas duplas, sem os escapes da especificação; trocar por um parser completo se algum app abrir errado.
fn exec_argv(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for ch in exec.chars() {
        match ch {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args.retain(|arg| !(arg.len() == 2 && arg.starts_with('%')));
    args
}

/// Fixa (ou solta, com `None`) a placa de um app. Grava só na pasta do usuário.
fn set_gpu(dirs: &[PathBuf], id: &str, pci: Option<&str>) -> anyhow::Result<()> {
    let (user, system) = dirs
        .split_first()
        .ok_or_else(|| anyhow::anyhow!("sem pasta do usuário"))?;
    let user_file = user.join(id);
    let system_file = system.iter().map(|dir| dir.join(id)).find(|p| p.exists());
    let current = std::fs::read_to_string(&user_file).ok();

    match (current, &system_file) {
        // Atalho que o usuário personalizou, ou que só existe na pasta dele: muda só o Exec.
        (Some(own), system) if system.is_none() || !own.contains(MARK) => {
            let text = with_gpu(&own, pci);
            write(&user_file, &text.replace(&format!("{MARK}\n"), ""))
        }
        (current, Some(system)) => match pci {
            Some(_) => write(
                &user_file,
                &with_gpu(&std::fs::read_to_string(system)?, pci),
            ),
            // Sem placa: some a nossa cópia e o atalho do sistema volta a valer.
            None if current.is_some() => Ok(std::fs::remove_file(&user_file)?),
            None => Ok(()),
        },
        (_, None) => anyhow::bail!("atalho {id} não encontrado"),
    }
}

/// Reescreve todo `Exec=` (inclusive das ações) com a placa e marca o atalho.
fn with_gpu(text: &str, pci: Option<&str>) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with("X-DevStation-Gpu=") {
            continue;
        }
        if let Some(exec) = line.strip_prefix("Exec=") {
            let exec = strip_gpu(exec);
            match pci {
                Some(pci) => out.push_str(&format!("Exec=env DRI_PRIME={} {exec}", prime(pci))),
                None => out.push_str(&format!("Exec={exec}")),
            }
        } else {
            out.push_str(line);
        }
        out.push('\n');
        if line.trim() == "[Desktop Entry]" && pci.is_some() {
            out.push_str(MARK);
            out.push('\n');
        }
    }
    out
}

fn write(path: &Path, text: &str) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIREFOX: &str = "[Desktop Entry]\nName=Firefox\nExec=/usr/lib/firefox/firefox %u\nType=Application\n\n[Desktop Action new-window]\nName=Nova janela\nExec=/usr/lib/firefox/firefox --new-window %u\n";

    #[test]
    fn pci_round_trips_through_dri_prime() {
        assert_eq!(prime("0000:26:00.0"), "pci-0000_26_00_0");
        let text = with_gpu(FIREFOX, Some("0000:26:00.0"));
        let app = parse("firefox.desktop", &text).unwrap();
        assert_eq!(app.gpu.as_deref(), Some("0000:26:00.0"));
        assert_eq!(app.name, "Firefox");
    }

    #[test]
    fn rewrites_every_exec_and_strips_on_reset() {
        let pinned = with_gpu(FIREFOX, Some("0000:26:00.0"));
        assert_eq!(
            pinned
                .matches("Exec=env DRI_PRIME=pci-0000_26_00_0 ")
                .count(),
            2
        );
        assert!(pinned.contains(MARK));
        // Trocar de placa não empilha dois `env`.
        let moved = with_gpu(&pinned, Some("0000:2f:00.0"));
        assert_eq!(moved.matches("DRI_PRIME=").count(), 2);
        assert!(moved.contains("pci-0000_2f_00_0"));
        assert_eq!(moved.matches(MARK).count(), 1);
        // Soltar volta ao Exec original.
        assert_eq!(with_gpu(&pinned, None), FIREFOX);
    }

    #[test]
    fn hides_what_the_menu_hides() {
        assert!(
            parse(
                "a.desktop",
                "[Desktop Entry]\nName=A\nExec=a\nNoDisplay=true\n"
            )
            .is_none()
        );
        assert!(parse("b.desktop", "[Desktop Entry]\nName=B\nType=Link\nExec=b\n").is_none());
        // Chave de uma ação não vale pelo app.
        let app = parse(
            "c.desktop",
            "[Desktop Entry]\nName=C\nExec=c\n[Desktop Action x]\nName=X\n",
        )
        .unwrap();
        assert_eq!(app.name, "C");
    }

    #[test]
    fn exec_argv_drops_field_codes_and_keeps_quotes() {
        assert_eq!(
            exec_argv("\"/opt/My App/app\" --url -- %u"),
            vec!["/opt/My App/app", "--url", "--"]
        );
        assert_eq!(
            strip_gpu("env DRI_PRIME=pci-0000_26_00_0 discord %u"),
            "discord %u"
        );
        assert_eq!(strip_gpu("env FOO=1 app"), "env FOO=1 app");
        assert_eq!(
            strip_gpu(
                "env DRI_PRIME=pci-0000_26_00_0 /usr/bin/discord --render-node-override=/dev/dri/renderD128 --url -- %u"
            ),
            "/usr/bin/discord --url -- %u"
        );
    }

    #[test]
    fn set_gpu_writes_copy_and_reset_removes_it() {
        let root = std::env::temp_dir().join(format!("devstation-gpu-{}", std::process::id()));
        let (user, system) = (root.join("user"), root.join("system"));
        std::fs::create_dir_all(&system).unwrap();
        std::fs::write(system.join("firefox.desktop"), FIREFOX).unwrap();
        let dirs = vec![user.clone(), system.clone()];

        set_gpu(&dirs, "firefox.desktop", Some("0000:26:00.0")).unwrap();
        let listed = apps(&dirs);
        assert_eq!(listed[0].gpu.as_deref(), Some("0000:26:00.0"));

        set_gpu(&dirs, "firefox.desktop", None).unwrap();
        assert!(!user.join("firefox.desktop").exists());
        assert_eq!(apps(&dirs)[0].gpu, None);
        // O atalho do sistema nunca é tocado.
        assert_eq!(
            std::fs::read_to_string(system.join("firefox.desktop")).unwrap(),
            FIREFOX
        );

        // Atalho próprio do usuário, sem marca, não é apagado ao soltar.
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(
            user.join("firefox.desktop"),
            "[Desktop Entry]\nName=Meu\nExec=ff\n",
        )
        .unwrap();
        // Fixar e soltar a placa mantém o que o usuário personalizou.
        set_gpu(&dirs, "firefox.desktop", Some("0000:26:00.0")).unwrap();
        let app = &apps(&dirs)[0];
        assert_eq!((app.name.as_str(), app.gpu.is_some()), ("Meu", true));
        set_gpu(&dirs, "firefox.desktop", None).unwrap();
        assert_eq!(
            std::fs::read_to_string(user.join("firefox.desktop")).unwrap(),
            "[Desktop Entry]\nName=Meu\nExec=ff\n"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
