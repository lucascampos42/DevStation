//! Ferramentas: versões dos programas de desenvolvimento e unidades systemd
//! com falha, com a opção de reiniciar uma unidade.

use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::proc;
use crate::ui::modals::ConfirmRequest;

mod ui;

#[derive(Clone, Default)]
pub(crate) struct Tool {
    pub(crate) name: String,
    pub(crate) version: String,
}

#[derive(Clone, Default)]
pub(crate) struct Info {
    pub(crate) tools: Vec<Tool>,
    pub(crate) failed: Vec<String>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) seq: u64,
}

pub(crate) struct Tools {
    info: Arc<Mutex<Info>>,
    message: Arc<Mutex<Option<String>>>,
    pending: Option<String>,
    confirm: Option<ConfirmRequest>,
    ctx: egui::Context,
}

/// Programas consultados com `--version` (ou o argumento indicado).
const PROBES: [(&str, &str); 14] = [
    ("git", "--version"),
    ("rustc", "--version"),
    ("cargo", "--version"),
    ("node", "--version"),
    ("npm", "--version"),
    ("python3", "--version"),
    ("docker", "--version"),
    ("podman", "--version"),
    ("flatpak", "--version"),
    ("pacman", "--version"),
    ("code", "--version"),
    ("rg", "--version"),
    ("fd", "--version"),
    ("tmux", "-V"),
];

impl Tools {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let tools = Self {
            info: Arc::new(Mutex::new(Info::default())),
            message: Arc::new(Mutex::new(None)),
            pending: None,
            confirm: None,
            ctx,
        };
        tools.refresh();
        tools
    }

    pub(crate) fn refresh(&self) {
        let slot = self.info.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = slot.lock() {
            guard.loading = true;
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let seq = slot.lock().map(|g| g.seq + 1).unwrap_or(1);
            let info = collect(seq);
            if let Ok(mut guard) = slot.lock() {
                *guard = info;
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn restart(&mut self, unit: &str) {
        self.pending = Some(unit.to_string());
        self.confirm = Some(ConfirmRequest {
            heading: "Reiniciar o serviço?".to_string(),
            body: format!(
                "{unit}\n\nO serviço é parado e iniciado de novo. Um pedido de senha do sistema pode aparecer."
            ),
            action: "Reiniciar".to_string(),
            danger: true,
        });
    }

    fn run_restart(&mut self, unit: String) {
        let slot = self.message.clone();
        let ctx = self.ctx.clone();
        let info = self.info.clone();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(format!("Reiniciando {unit}…"));
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let text = match proc::run("pkexec", &["systemctl", "restart", &unit]) {
                Ok(_) => format!("{unit} reiniciado"),
                Err(err) => format!("Falha: {err:#}"),
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(text);
            }
            let seq = info.lock().map(|g| g.seq + 1).unwrap_or(1);
            let fresh = collect(seq);
            if let Ok(mut guard) = info.lock() {
                *guard = fresh;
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
    for (program, arg) in PROBES {
        if let Some(tool) = probe(program, arg) {
            info.tools.push(tool);
        }
    }
    match proc::run("systemctl", &["--failed", "--no-legend", "--plain"]) {
        Ok(raw) => {
            info.failed = raw
                .lines()
                .filter_map(|line| line.split_whitespace().next())
                .map(str::to_string)
                .collect();
        }
        Err(err) => info.error = Some(format!("{err:#}")),
    }
    info
}

fn probe(program: &str, arg: &str) -> Option<Tool> {
    let out = proc::output(program, &[arg]).ok()?;
    if !out.status.success() {
        return None;
    }
    let mut text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    }
    let version = text.lines().next().unwrap_or_default().trim().to_string();
    if version.is_empty() {
        return None;
    }
    Some(Tool {
        name: program.to_string(),
        version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_git() {
        if let Some(tool) = probe("git", "--version") {
            assert_eq!(tool.name, "git");
            assert!(tool.version.to_lowercase().contains("git"));
        }
    }
}
