//! Sistema: atualizações pendentes (pacman e flatpak), contagem de pacotes e
//! atualização com confirmação.

use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::proc;
use crate::ui::modals::ConfirmRequest;

mod ui;

#[derive(Clone, Default)]
pub(crate) struct Info {
    pub(crate) updates: Vec<String>,
    pub(crate) flatpaks: Vec<String>,
    pub(crate) packages: usize,
    pub(crate) flatpak_count: usize,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) seq: u64,
}

pub(crate) struct System {
    info: Arc<Mutex<Info>>,
    message: Arc<Mutex<Option<String>>>,
    pending: Option<Kind>,
    confirm: Option<ConfirmRequest>,
    ctx: egui::Context,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Packages,
    Flatpak,
}

impl Kind {
    fn heading(self) -> &'static str {
        match self {
            Kind::Packages => "Atualizar os pacotes do sistema?",
            Kind::Flatpak => "Atualizar os aplicativos flatpak?",
        }
    }

    fn body(self) -> &'static str {
        match self {
            Kind::Packages => {
                "Um `pacman -Syu` completo é executado. Uma senha do sistema pode ser pedida.\n\n\
                 Feche outros gerenciadores de pacotes antes de continuar."
            }
            Kind::Flatpak => "`flatpak update -y` é executado para todos os aplicativos.",
        }
    }
}

impl System {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let system = Self {
            info: Arc::new(Mutex::new(Info::default())),
            message: Arc::new(Mutex::new(None)),
            pending: None,
            confirm: None,
            ctx,
        };
        system.refresh();
        system
    }

    pub(crate) fn refresh(&self) {
        let slot = self.info.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = slot.lock() {
            guard.loading = true;
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let seq = slot.lock().map(|guard| guard.seq + 1).unwrap_or(1);
            let info = collect(seq);
            if let Ok(mut guard) = slot.lock() {
                *guard = info;
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn ask(&mut self, kind: Kind) {
        self.pending = Some(kind);
        self.confirm = Some(ConfirmRequest {
            heading: kind.heading().to_string(),
            body: kind.body().to_string(),
            action: "Atualizar".to_string(),
            danger: true,
        });
    }

    fn run_update(&mut self, kind: Kind) {
        let slot = self.message.clone();
        let ctx = self.ctx.clone();
        let info = self.info.clone();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some("Atualizando…".to_string());
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let result = match kind {
                Kind::Packages => proc::run("pkexec", &["pacman", "-Syu", "--noconfirm"]),
                Kind::Flatpak => proc::run("flatpak", &["update", "-y"]),
            };
            let text = match result {
                Ok(_) => "Atualização concluída".to_string(),
                Err(err) => format!("Falha: {err:#}"),
            };
            let seq = info.lock().map(|guard| guard.seq + 1).unwrap_or(1);
            let fresh = collect(seq);
            if let Ok(mut guard) = info.lock() {
                *guard = fresh;
            }
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(text);
            }
            ctx.request_repaint();
        });
    }
}

fn collect(seq: u64) -> Info {
    let mut info = Info {
        seq,
        ..Info::default()
    };

    match checkupdates() {
        Ok(updates) => info.updates = updates,
        Err(err) => info.error = Some(err),
    }
    info.flatpaks = flatpak_updates();
    info.packages = count_lines("pacman", &["-Q"]);
    info.flatpak_count = count_lines(
        "flatpak",
        &["list", "--app", "--columns=application", "--noninteractive"],
    );
    info
}

fn checkupdates() -> Result<Vec<String>, String> {
    let Ok(out) = proc::output("checkupdates", &[]) else {
        return pacman_pending();
    };
    // `checkupdates` usa 2 quando não há atualizações.
    if out.status.code() == Some(2) {
        return Ok(Vec::new());
    }
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect())
}

fn pacman_pending() -> Result<Vec<String>, String> {
    let out = proc::output("pacman", &["-Qu"]).map_err(|err| format!("{err:#}"))?;
    if !out.status.success() {
        // Exit 1 sem saída aqui só significa "nada pendente".
        if out.stdout.is_empty() {
            return Ok(Vec::new());
        }
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect())
}

fn flatpak_updates() -> Vec<String> {
    proc::run(
        "flatpak",
        &[
            "remote-ls",
            "--updates",
            "--columns=application,branch",
            "--noninteractive",
        ],
    )
    .map(|raw| raw.lines().map(str::to_string).collect())
    .unwrap_or_default()
}

fn count_lines(program: &str, args: &[&str]) -> usize {
    proc::output(program, args)
        .map(|out| String::from_utf8_lossy(&out.stdout).lines().count())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkupdates_or_pacman_does_not_panic() {
        let result = checkupdates();
        assert!(result.is_ok() || result.is_err());
    }
}
