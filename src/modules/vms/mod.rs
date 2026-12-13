//! Máquinas virtuais do libvirt (QEMU/KVM) via `virsh`, na conexão do sistema:
//! a mesma que o virt-manager usa, então os dois enxergam as mesmas VMs.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;

use crate::proc;
use crate::ui::modals::ConfirmRequest;

mod create;
mod ui;

const URI: &str = "qemu:///system";
const EVERY: Duration = Duration::from_secs(3);

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Vm {
    pub(crate) name: String,
    /// Como o virsh escreve: "running", "shut off", "paused"…
    pub(crate) state: String,
}

impl Vm {
    pub(crate) fn running(&self) -> bool {
        self.state == "running"
    }

    pub(crate) fn off(&self) -> bool {
        self.state == "shut off"
    }
}

#[derive(Clone, Default)]
pub(crate) struct Detail {
    pub(crate) name: String,
    pub(crate) info: Vec<(String, String)>,
    /// (alvo, caminho do arquivo) dos discos.
    pub(crate) disks: Vec<(String, String)>,
    pub(crate) addresses: Vec<String>,
    /// Nomes dos snapshots existentes.
    pub(crate) snapshots: Vec<String>,
    /// `virsh dominfo`: "Autostart: enable".
    pub(crate) autostart: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Lists {
    pub(crate) vms: Vec<Vm>,
    pub(crate) error: Option<String>,
    pub(crate) loaded: bool,
    pub(crate) asks_password: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    Start,
    Shutdown,
    Reboot,
    Destroy,
}

impl Action {
    fn verb(self) -> &'static str {
        match self {
            Action::Start => "start",
            Action::Shutdown => "shutdown",
            Action::Reboot => "reboot",
            Action::Destroy => "destroy",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Action::Start => "Ligando",
            Action::Shutdown => "Desligando",
            Action::Reboot => "Reiniciando",
            Action::Destroy => "Desligamento forçado",
        }
    }
}

enum Pending {
    Action(String, Action),
    Backup(String),
    /// (VM, rótulo, argumentos do virsh) de snapshot ou autostart.
    Command(String, String, Vec<String>),
}

pub(crate) struct Vms {
    lists: Arc<Mutex<Lists>>,
    detail: Arc<Mutex<Option<Detail>>>,
    message: Arc<Mutex<Option<String>>>,
    pub(crate) selected: Option<String>,
    /// Pasta dos backups, vinda de Configurações.
    pub(crate) backup_dir: String,
    confirm: Option<ConfirmRequest>,
    pending: Option<Pending>,
    /// Formulário de nova VM, quando aberto.
    form: Option<create::Form>,
    /// Ligado enquanto o módulo está à vista.
    active: Arc<AtomicBool>,
    ctx: egui::Context,
}

impl Vms {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let lists = Arc::new(Mutex::new(Lists::default()));
        let active = Arc::new(AtomicBool::new(false));
        spawn_poller(lists.clone(), active.clone(), ctx.clone());
        Self {
            lists,
            detail: Arc::default(),
            message: Arc::default(),
            selected: None,
            backup_dir: "~/VMs/backup".to_string(),
            confirm: None,
            pending: None,
            form: None,
            active,
            ctx,
        }
    }

    pub(crate) fn set_active(&self, on: bool) {
        self.active.store(on, Ordering::Relaxed);
    }

    pub(crate) fn refresh(&self) {
        let lists = self.lists.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            publish(&lists, read_list());
            ctx.request_repaint();
        });
        if let Some(name) = self.selected.clone() {
            self.load_detail(name);
        }
    }

    fn lists(&self) -> Lists {
        self.lists.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn select(&mut self, name: &str) {
        if self.selected.as_deref() == Some(name) {
            return;
        }
        self.selected = Some(name.to_string());
        self.say(None);
        // A leitura atrasada da VM anterior fica no espaço antigo.
        self.detail = Arc::default();
        self.load_detail(name.to_string());
    }

    fn load_detail(&self, name: String) {
        let slot = self.detail.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let detail = read_detail(&name);
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(detail);
            }
            ctx.request_repaint();
        });
    }

    fn say(&self, text: Option<String>) {
        if let Ok(mut guard) = self.message.lock() {
            *guard = text;
        }
    }

    /// Ações que derrubam a VM sem avisar o sistema dela pedem confirmação.
    fn ask(&mut self, name: &str, action: Action) {
        if action != Action::Destroy {
            self.run(name.to_string(), action);
            return;
        }
        self.confirm = Some(ConfirmRequest {
            heading: format!("Desligar {name} à força?"),
            body: "Equivale a tirar da tomada: o sistema da VM não fecha os programas \
                   e dados não salvos se perdem. Use só se \"Desligar\" não funcionar."
                .to_string(),
            action: "Desligar à força".to_string(),
            danger: true,
        });
        self.pending = Some(Pending::Action(name.to_string(), action));
    }

    fn run(&self, name: String, action: Action) {
        let label = format!("{} {name}", action.label());
        let args = vargs(&[action.verb(), &name]);
        self.run_command(name, label, args);
    }

    fn ask_snapshot_create(&mut self, name: &str) {
        let stamp = jiff::ZonedDateTime::now()
            .strftime("%Y%m%d-%H%M%S")
            .to_string();
        self.ask_command(
            format!("Criar snapshot de {name}?"),
            format!(
                "virsh snapshot-create-as {name} {stamp}\n\nGuarda o estado atual do disco \
                 (e da memória, se a VM estiver ligada). O snapshot fica dentro do disco da VM."
            ),
            "Criar snapshot",
            false,
            name,
            vargs(&["snapshot-create-as", name, &stamp]),
        );
    }

    fn ask_snapshot_revert(&mut self, name: &str, snapshot: &str) {
        self.ask_command(
            format!("Voltar {name} para o snapshot \"{snapshot}\"?"),
            format!(
                "virsh snapshot-revert {name} {snapshot}\n\nO estado atual da VM é descartado \
                 e o conteúdo do disco volta ao momento do snapshot. A VM é desligada antes."
            ),
            "Reverter",
            true,
            name,
            vargs(&["snapshot-revert", name, snapshot]),
        );
    }

    fn ask_snapshot_delete(&mut self, name: &str, snapshot: &str) {
        self.ask_command(
            format!("Apagar o snapshot \"{snapshot}\"?"),
            format!(
                "virsh snapshot-delete {name} {snapshot}\n\nO ponto de retorno é apagado; \
                 o disco atual não muda."
            ),
            "Apagar snapshot",
            true,
            name,
            vargs(&["snapshot-delete", name, snapshot]),
        );
    }

    fn ask_autostart(&mut self, name: &str, enable: bool) {
        let (label, body) = if enable {
            (
                "Ligar a VM junto com o host?",
                format!(
                    "virsh autostart {name}\n\nO libvirtd inicia {name} quando o computador liga."
                ),
            )
        } else {
            (
                "Parar de ligar a VM junto com o host?",
                format!(
                    "virsh autostart --disable {name}\n\nO libvirtd deixa de iniciar {name} sozinho."
                ),
            )
        };
        self.ask_command(
            label.to_string(),
            body,
            if enable {
                "Ativar autostart"
            } else {
                "Desativar autostart"
            },
            false,
            name,
            if enable {
                vargs(&["autostart", name])
            } else {
                vargs(&["autostart", "--disable", name])
            },
        );
    }

    fn ask_command(
        &mut self,
        heading: String,
        body: String,
        action: &str,
        danger: bool,
        name: &str,
        args: Vec<String>,
    ) {
        self.confirm = Some(ConfirmRequest {
            heading,
            body,
            action: action.to_string(),
            danger,
        });
        self.pending = Some(Pending::Command(name.to_string(), action.to_string(), args));
    }

    fn run_command(&self, name: String, label: String, args: Vec<String>) {
        let message = self.message.clone();
        let lists = self.lists.clone();
        let detail = self.detail.clone();
        let ctx = self.ctx.clone();
        self.say(Some(format!("{label}…")));
        std::thread::spawn(move || {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let text = match virsh(&refs) {
                Ok(_) => format!("{label}: ok"),
                Err(err) => format!("{label} falhou: {err:#}"),
            };
            if let Ok(mut guard) = message.lock() {
                *guard = Some(text);
            }
            publish(&lists, read_list());
            let fresh = read_detail(&name);
            if let Ok(mut guard) = detail.lock()
                && guard.as_ref().is_some_and(|d| d.name == name)
            {
                *guard = Some(fresh);
            }
            ctx.request_repaint();
        });
    }

    fn ask_backup(&mut self, name: &str) {
        let dir = crate::modules::repos::expand(&self.backup_dir);
        self.confirm = Some(ConfirmRequest {
            heading: format!("Fazer backup de {name}?"),
            body: format!(
                "Copia a configuração (XML) e os discos da VM para\n{}\n\n\
                 Pode levar vários minutos, conforme o tamanho dos discos.",
                dir.display()
            ),
            action: "Fazer backup".to_string(),
            danger: false,
        });
        self.pending = Some(Pending::Backup(name.to_string()));
    }

    fn backup(&self, name: String) {
        let message = self.message.clone();
        let ctx = self.ctx.clone();
        let root = crate::modules::repos::expand(&self.backup_dir);
        self.say(Some(format!("Backup de {name}: copiando…")));
        std::thread::spawn(move || {
            let text = match backup(&name, &root) {
                Ok(dir) => format!("Backup de {name} salvo em {}", dir.display()),
                Err(err) => format!("Backup de {name} falhou: {err:#}"),
            };
            if let Ok(mut guard) = message.lock() {
                *guard = Some(text);
            }
            ctx.request_repaint();
        });
    }
}

/// Abre a tela da VM e devolve o aviso para mostrar.
fn open_console(name: &str) -> String {
    let viewer = std::process::Command::new("virt-viewer")
        .args(["--connect", URI, "--wait", name])
        .spawn();
    match viewer {
        Ok(child) => {
            proc::reap(child);
            "Abrindo a tela no virt-viewer".to_string()
        }
        Err(_) => std::process::Command::new("virt-manager")
            .args(["--connect", URI, "--show-domain-console", name])
            .spawn()
            .map(|child| {
                proc::reap(child);
                "Abrindo a tela no virt-manager".to_string()
            })
            .unwrap_or_else(|_| "Instale virt-viewer ou virt-manager para ver a tela".to_string()),
    }
}

/// Consulta pela conexão somente leitura: o libvirt só pede senha para administrar,
/// e a lista é relida a cada poucos segundos.
fn look(args: &[&str]) -> anyhow::Result<String> {
    virsh(&[&["-r"], args].concat())
}

/// Fora do grupo `libvirt`, cada ação nas VMs pede senha.
fn asks_password() -> bool {
    static ASKS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKS.get_or_init(|| {
        proc::run("id", &["-nG"]).is_ok_and(|groups| {
            !groups
                .split_whitespace()
                .any(|g| g == "libvirt" || g == "root")
        })
    })
}

fn virsh(args: &[&str]) -> anyhow::Result<String> {
    // O virsh traduz os estados ("desligado"), e o código compara em inglês.
    let out = std::process::Command::new("virsh")
        .args(["-c", URI])
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .env_remove("LANGUAGE")
        .output()
        .map_err(|err| anyhow::anyhow!("falha ao executar virsh: {err}"))?;
    if !out.status.success() {
        return Err(proc::failure(&out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn vargs(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn publish(lists: &Arc<Mutex<Lists>>, value: Lists) {
    if let Ok(mut guard) = lists.lock() {
        *guard = value;
    }
}

fn spawn_poller(lists: Arc<Mutex<Lists>>, active: Arc<AtomicBool>, ctx: egui::Context) {
    super::poll(active, EVERY, move || {
        let fresh = read_list();
        let changed = lists
            .lock()
            .map(|g| !g.loaded || g.vms != fresh.vms || g.error != fresh.error);
        publish(&lists, fresh);
        if changed.unwrap_or(true) {
            ctx.request_repaint();
        }
    });
}

fn read_list() -> Lists {
    if !proc::on_path("virsh") {
        return Lists {
            error: Some("virsh não encontrado".to_string()),
            loaded: true,
            ..Lists::default()
        };
    }
    let names = match look(&["list", "--all", "--name"]) {
        Ok(raw) => raw,
        Err(err) => {
            return Lists {
                error: Some(format!("{err:#}")),
                loaded: true,
                ..Lists::default()
            };
        }
    };
    let vms = names
        .lines()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|name| Vm {
            name: name.to_string(),
            state: look(&["domstate", name])
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "desconhecido".to_string()),
        })
        .collect();
    Lists {
        vms,
        error: None,
        loaded: true,
        asks_password: asks_password(),
    }
}

fn read_detail(name: &str) -> Detail {
    let info = look(&["dominfo", name])
        .map(|raw| parse_pairs(&raw))
        .unwrap_or_default();
    let disks = look(&["domblklist", name, "--details"])
        .map(|raw| parse_disks(&raw))
        .unwrap_or_default();
    let addresses = look(&["domifaddr", name])
        .map(|raw| parse_addresses(&raw))
        .unwrap_or_default();
    let snapshots = look(&["snapshot-list", name, "--name"])
        .map(|raw| {
            raw.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let autostart = info
        .iter()
        .any(|(key, value)| key == "Autostart" && value == "enable");
    Detail {
        name: name.to_string(),
        info,
        disks,
        addresses,
        snapshots,
        autostart,
    }
}

/// "Chave:   valor" por linha (saída do dominfo).
fn parse_pairs(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// Linhas "file disk vda /caminho" do domblklist --details; ignora cdrom e vazios.
fn parse_disks(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let (kind, device, target) = (parts.next()?, parts.next()?, parts.next()?);
            let source = parts.collect::<Vec<_>>().join(" ");
            (kind == "file" && device == "disk" && source.starts_with('/'))
                .then(|| (target.to_string(), source))
        })
        .collect()
}

/// Endereços da tabela do domifaddr ("vnet0 52:54:… ipv4 192.168.122.10/24").
fn parse_addresses(raw: &str) -> Vec<String> {
    raw.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            (parts.len() >= 4 && parts[2].starts_with("ipv")).then(|| parts[3].to_string())
        })
        .collect()
}

/// Backup a frio: XML + cópia de cada disco. Exige a VM desligada.
fn backup(name: &str, root: &Path) -> anyhow::Result<PathBuf> {
    let state = look(&["domstate", name])?;
    if state.trim() != "shut off" {
        anyhow::bail!("desligue a VM antes do backup");
    }
    let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M");
    let dir = root.join(format!("{name}-{stamp}"));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(format!("{name}.xml")), look(&["dumpxml", name])?)?;
    let disks = parse_disks(&look(&["domblklist", name, "--details"])?);
    for (target, source) in disks {
        let file = Path::new(&source)
            .file_name()
            // O alvo no nome: dois discos de pastas diferentes podem se chamar igual.
            .map(|f| format!("{target}-{}", f.to_string_lossy()))
            .unwrap_or_else(|| format!("{target}.img"));
        let out = dir.join(file);
        let out_str = out.display().to_string();
        // Discos em /var/lib/libvirt são do root: o libvirtd copia por nós.
        // Fora de um pool, cai para a cópia direta.
        if virsh(&["vol-download", &source, &out_str]).is_err() {
            std::fs::copy(&source, &out)
                .map_err(|err| anyhow::anyhow!("copiar {source}: {err}"))?;
        }
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_virsh_outputs() {
        let disks = " Type   Device   Target   Source\n\
            ------------------------------------------------\n \
            file   disk     vda      /var/lib/libvirt/images/deb 12.qcow2\n \
            file   cdrom    sda      -\n";
        assert_eq!(
            parse_disks(disks),
            vec![(
                "vda".to_string(),
                "/var/lib/libvirt/images/deb 12.qcow2".to_string()
            )]
        );

        let addr = " Name       MAC address          Protocol     Address\n\
            ----------------------------------------------------------\n \
            vnet0      52:54:00:aa:bb:cc    ipv4         192.168.122.10/24\n";
        assert_eq!(parse_addresses(addr), vec!["192.168.122.10/24"]);

        let info = parse_pairs("Id:             1\nName:           deb\nCPU(s):         4\n");
        assert_eq!(info[2], ("CPU(s)".to_string(), "4".to_string()));
    }
}
