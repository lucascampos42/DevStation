//! Sistema: atualizações pendentes (pacman, AUR e flatpak), contagem de pacotes e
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
    /// Pacotes do AUR com versão nova, segundo o ajudante instalado.
    pub(crate) aur: Vec<String>,
    /// `paru` ou `yay`, o que estiver no PATH.
    pub(crate) aur_helper: Option<&'static str>,
    pub(crate) packages: usize,
    pub(crate) flatpak_count: usize,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) seq: u64,
    pub(crate) cache_bytes: u64,
    pub(crate) orphans: Vec<String>,
    pub(crate) journal_usage: String,
}

#[derive(Clone, Default)]
pub(crate) struct LogState {
    pub(crate) entries: Vec<String>,
    pub(crate) error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) seq: u64,
}

pub(crate) struct System {
    info: Arc<Mutex<Info>>,
    logs: Arc<Mutex<LogState>>,
    message: Arc<Mutex<Option<String>>>,
    /// Depois de "Limpar", só mostra erros a partir deste instante.
    logs_since: Option<String>,
    pending: Option<Kind>,
    confirm: Option<ConfirmRequest>,
    ctx: egui::Context,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Packages,
    Flatpak,
    Cache,
    Journal,
    Orphans(Vec<String>),
}

impl Kind {
    fn heading(&self) -> &'static str {
        match self {
            Kind::Packages => "Atualizar os pacotes do sistema?",
            Kind::Flatpak => "Atualizar os aplicativos flatpak?",
            Kind::Cache => "Limpar o cache do pacman?",
            Kind::Journal => "Reduzir o journal do systemd?",
            Kind::Orphans(_) => "Remover os pacotes órfãos?",
        }
    }

    fn done(&self) -> &'static str {
        match self {
            Kind::Packages | Kind::Flatpak => "Atualização concluída",
            Kind::Cache => "Cache do pacman limpo",
            Kind::Journal => "Journal reduzido",
            Kind::Orphans(_) => "Pacotes órfãos removidos",
        }
    }

    fn body(&self) -> &'static str {
        match self {
            Kind::Packages => {
                "Um `pacman -Syu` completo é executado. Uma senha do sistema pode ser pedida.\n\n\
                 Feche outros gerenciadores de pacotes antes de continuar."
            }
            Kind::Flatpak => "`flatpak update -y` é executado para todos os aplicativos.",
            Kind::Cache => {
                "`pacman -Sc` remove do cache só os pacotes que não estão instalados.\n\n\
                 As versões instaladas continuam disponíveis para reinstalação offline."
            }
            Kind::Journal => {
                "`journalctl --vacuum-size=200M` apaga os logs mais antigos do systemd até \
                 o journal ficar em 200 MB.\n\nOs logs recentes são mantidos."
            }
            Kind::Orphans(_) => {
                "`pacman -Rns` remove os pacotes que ninguém mais depende, com as \
                 dependências e os arquivos de configuração.\n\nRevise a lista antes de continuar."
            }
        }
    }
}

impl System {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let system = Self {
            info: Arc::new(Mutex::new(Info::default())),
            logs: Arc::new(Mutex::new(LogState::default())),
            logs_since: None,
            message: Arc::new(Mutex::new(None)),
            pending: None,
            confirm: None,
            ctx,
        };
        system.refresh();
        system.refresh_logs();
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

    /// Esconde os erros já vistos: a lista volta vazia e só mostra os novos.
    /// Não apaga nada do journal.
    pub(crate) fn clear_logs(&mut self) {
        self.logs_since = Some(
            jiff::ZonedDateTime::now()
                .strftime("%Y-%m-%d %H:%M:%S")
                .to_string(),
        );
        if let Ok(mut guard) = self.logs.lock() {
            guard.entries.clear();
        }
    }

    pub(crate) fn refresh_logs(&self) {
        let since = self.logs_since.clone();
        let slot = self.logs.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = slot.lock() {
            guard.loading = true;
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let seq = slot.lock().map(|guard| guard.seq + 1).unwrap_or(1);
            let mut args = vec![
                // Sem isto, a lista vazia vem com uma linha "-- No entries --".
                "-q",
                "-p",
                "err",
                "-b",
                "-n",
                "200",
                "--no-pager",
                "-o",
                "short-iso",
            ];
            if let Some(since) = &since {
                args.extend(["--since", since]);
            }
            let state = match proc::output("journalctl", &args) {
                Ok(out) if !out.status.success() => LogState {
                    error: Some(format!("{:#}", proc::failure(&out))),
                    seq,
                    ..LogState::default()
                },
                Ok(out) => LogState {
                    entries: String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .map(str::to_string)
                        .collect(),
                    seq,
                    loading: false,
                    ..LogState::default()
                },
                Err(err) => LogState {
                    error: Some(format!("{err:#}")),
                    seq,
                    loading: false,
                    ..LogState::default()
                },
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = state;
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn ask(&mut self, kind: Kind) {
        let action = match &kind {
            Kind::Packages | Kind::Flatpak => "Atualizar",
            Kind::Cache => "Limpar",
            Kind::Journal => "Reduzir",
            Kind::Orphans(_) => "Remover",
        };
        let request = ConfirmRequest {
            heading: kind.heading().to_string(),
            body: kind.body().to_string(),
            action: action.to_string(),
            danger: true,
        };
        self.pending = Some(kind);
        self.confirm = Some(request);
    }

    /// O ajudante do AUR compila pacotes e pede a senha por conta própria, e
    /// não deve rodar como root: por isso abre num terminal, e não via pkexec.
    pub(crate) fn update_aur(&self, helper: &str) {
        let text = match proc::spawn_in_terminal(&proc::hold_open(helper, &["-Sua"]), None) {
            Ok(text) => format!("{text}. Ao terminar, clique em Verificar de novo."),
            Err(err) => err,
        };
        if let Ok(mut guard) = self.message.lock() {
            *guard = Some(text);
        }
    }

    fn run_update(&mut self, kind: Kind) {
        let slot = self.message.clone();
        let ctx = self.ctx.clone();
        let info = self.info.clone();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some("Executando…".to_string());
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let done = kind.done();
            let result = match kind {
                Kind::Packages => proc::run("pkexec", &["pacman", "-Syu", "--noconfirm"]),
                Kind::Flatpak => proc::run("flatpak", &["update", "-y"]),
                Kind::Cache => proc::run("pkexec", &["pacman", "-Sc", "--noconfirm"]),
                Kind::Journal => proc::run("pkexec", &["journalctl", "--vacuum-size=200M"]),
                Kind::Orphans(list) => {
                    let mut args = vec!["pacman", "-Rns", "--noconfirm"];
                    args.extend(list.iter().map(String::as_str));
                    proc::run("pkexec", &args)
                }
            };
            let text = match result {
                Ok(_) => done.to_string(),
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
    info.aur_helper = aur_helper();
    if let Some(helper) = info.aur_helper {
        info.aur = aur_updates(helper);
    }
    info.packages = count_lines("pacman", &["-Q"]);
    info.flatpak_count = count_lines(
        "flatpak",
        &["list", "--app", "--columns=application", "--noninteractive"],
    );
    info.cache_bytes = dir_bytes(std::path::Path::new("/var/cache/pacman/pkg"));
    info.orphans = proc::run("pacman", &["-Qtdq"])
        .map(|raw| raw.lines().map(str::to_string).collect())
        .unwrap_or_default();
    info.journal_usage = proc::run("journalctl", &["--disk-usage"])
        .map(|raw| raw.trim().to_string())
        .unwrap_or_default();
    info
}

/// Soma o tamanho dos arquivos de um diretório, sem descer em subpastas.
fn dir_bytes(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(|meta| meta.is_file())
        .map(|meta| meta.len())
        .sum()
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

fn aur_helper() -> Option<&'static str> {
    ["paru", "yay"]
        .into_iter()
        .find(|helper| proc::on_path(helper))
}

/// `-Qua` só olha o AUR; sai com 1 e sem saída quando não há nada.
fn aur_updates(helper: &str) -> Vec<String> {
    proc::output(helper, &["-Qua"])
        .map(|out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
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
