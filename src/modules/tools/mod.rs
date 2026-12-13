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
pub(crate) struct Unit {
    pub(crate) name: String,
    pub(crate) description: String,
}

#[derive(Clone, Default)]
pub(crate) struct Timer {
    pub(crate) name: String,
    /// Próxima execução, como o systemctl escreve ("Sat 2026-12-12 03:00:00 -03").
    pub(crate) next: String,
    pub(crate) activates: String,
}

#[derive(Clone, Default)]
pub(crate) struct Info {
    pub(crate) tools: Vec<Tool>,
    pub(crate) failed: Vec<Unit>,
    pub(crate) timers: Vec<Timer>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) seq: u64,
}

pub(crate) struct Tools {
    info: Arc<Mutex<Info>>,
    message: Arc<Mutex<Option<String>>>,
    /// (unidade, verbo do systemctl) aguardando confirmação.
    pending: Option<(String, String)>,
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

    pub(crate) fn act(&mut self, unit: &str, verb: &str) {
        let title = match verb {
            "stop" => "Parar a unidade?",
            "start" => "Iniciar a unidade?",
            _ => "Reiniciar a unidade?",
        };
        self.pending = Some((unit.to_string(), verb.to_string()));
        self.confirm = Some(ConfirmRequest {
            heading: title.to_string(),
            body: format!(
                "systemctl {verb} {unit}\n\nO systemctl roda como administrador (pkexec); \
                 um pedido de senha do sistema pode aparecer."
            ),
            action: title.trim_end_matches('?').to_string(),
            danger: verb != "start",
        });
    }

    fn run_act(&mut self, unit: String, verb: String) {
        let slot = self.message.clone();
        let ctx = self.ctx.clone();
        let info = self.info.clone();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(format!("{verb} {unit}…"));
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let text = match proc::run("pkexec", &["systemctl", &verb, &unit]) {
                Ok(_) => format!("{unit}: {verb} concluído"),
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
    match proc::run(
        "systemctl",
        &["--failed", "--no-legend", "--plain", "--no-pager"],
    ) {
        Ok(raw) => {
            info.failed = raw.lines().filter_map(parse_unit_line).collect();
        }
        Err(err) => info.error = Some(format!("{err:#}")),
    }
    if let Ok(raw) = proc::run(
        "systemctl",
        &[
            "list-timers",
            "--all",
            "--no-legend",
            "--plain",
            "--no-pager",
        ],
    ) {
        info.timers = raw.lines().filter_map(parse_timer_line).collect();
    }
    info
}

/// "unidade.service loaded failed failed Descrição com espaços".
fn parse_unit_line(line: &str) -> Option<Unit> {
    let (columns, description) = split_columns(line, 4);
    let name = columns.first()?.to_string();
    if name.is_empty() {
        return None;
    }
    Some(Unit {
        name,
        description: description.to_string(),
    })
}

/// "Sat 2026-12-12 03:00:00 -03  2h left  ...  unidade.timer  unidade.service".
/// As colunas do meio têm espaços, então o nome é achado pela extensão `.timer`.
fn parse_timer_line(line: &str) -> Option<Timer> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let index = tokens.iter().position(|token| token.ends_with(".timer"))?;
    let name = tokens[index].to_string();
    // Sem próxima execução, a coluna vem como "-" (ou "n/a" no systemd antigo).
    let next = if matches!(tokens[0], "-" | "n/a") {
        String::new()
    } else {
        tokens[..index.min(4)].join(" ")
    };
    let activates = tokens
        .get(index + 1)
        .copied()
        .unwrap_or_default()
        .to_string();
    Some(Timer {
        name,
        next,
        activates,
    })
}

/// Separa os primeiros `take` campos e devolve o resto (descrição com espaços).
fn split_columns(line: &str, take: usize) -> (Vec<&str>, &str) {
    let mut rest = line.trim();
    let mut columns = Vec::with_capacity(take);
    for _ in 0..take {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        columns.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    (columns, rest)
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

    #[test]
    fn parses_failed_units_with_description() {
        let line = "ssh.service loaded failed failed OpenBSD Secure Shell server";
        let unit = parse_unit_line(line).unwrap();
        assert_eq!(unit.name, "ssh.service");
        assert_eq!(unit.description, "OpenBSD Secure Shell server");
    }

    #[test]
    fn parses_timer_lines_from_the_real_format() {
        let line = "Sun 2026-12-13 00:00:00 -03       4h 0min Sat 2026-12-12 00:00:08 -03   19h ago shadow.timer                     shadow.service";
        let timer = parse_timer_line(line).unwrap();
        assert_eq!(timer.name, "shadow.timer");
        assert_eq!(timer.next, "Sun 2026-12-13 00:00:00 -03");
        assert_eq!(timer.activates, "shadow.service");

        let idle = "- - Sat 2026-12-12 00:00:08 -03 19h ago x.timer x.service";
        assert_eq!(parse_timer_line(idle).unwrap().next, "");
    }
}
