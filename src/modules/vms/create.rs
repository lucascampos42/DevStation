//! Formulário "Nova VM": confere o que costuma faltar e chama o `virt-install`.

use std::path::Path;
use std::sync::{Arc, Mutex};

use eframe::egui;
use egui::{RichText, Ui};

use super::{URI, Vms, look, open_console, publish, read_list, virsh};
use crate::proc;
use crate::theme;
use crate::ui::widgets::{hint, hud_card, outlined, primary};

type Slot<T> = Arc<Mutex<Option<T>>>;

#[derive(Clone)]
struct Spec {
    name: String,
    iso: String,
    memory_gb: u64,
    cpus: usize,
    disk_gb: u32,
}

pub(super) struct Form {
    spec: Spec,
    max_memory_gb: u64,
    max_cpus: usize,
    picked: Slot<String>,
    working: bool,
    result: Slot<Result<(), String>>,
    error: Option<String>,
}

impl Form {
    pub(super) fn new() -> Self {
        let max_memory_gb = sysinfo::System::new().map_or(4, |mut sys| {
            sys.refresh_memory();
            (sys.total_memory() >> 30).max(1)
        });
        let max_cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
        Self {
            spec: Spec {
                name: String::new(),
                iso: String::new(),
                memory_gb: 4.min(max_memory_gb),
                cpus: 2.min(max_cpus),
                disk_gb: 40,
            },
            max_memory_gb,
            max_cpus,
            picked: Arc::default(),
            working: false,
            result: Arc::default(),
            error: None,
        }
    }

    pub(super) fn working(&self) -> bool {
        self.working
    }
}

impl Vms {
    /// Desenha o formulário; com a VM criada, fecha e abre a tela dela.
    pub(super) fn create_ui(&mut self, ui: &mut Ui) {
        let Some(form) = &mut self.form else { return };
        if let Some(path) = form.picked.lock().ok().and_then(|mut g| g.take()) {
            form.spec.iso = path;
        }
        let done = form.result.lock().ok().and_then(|mut g| g.take());
        match done {
            Some(Ok(())) => {
                let name = form.spec.name.clone();
                self.form = None;
                self.select(&name);
                self.say(Some(open_console(&name)));
                return;
            }
            Some(Err(error)) => {
                form.working = false;
                form.error = Some(error);
            }
            None => {}
        }

        let mut close = false;
        ui.label(
            RichText::new("Nova máquina virtual")
                .font(theme::display(21.0))
                .color(theme::text()),
        );
        ui.add_space(12.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.set_max_width(620.0);
            hud_card(ui, |ui| {
                ui.add_enabled_ui(!form.working, |ui| fields(ui, form));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if primary(ui, !form.working, "Criar e abrir a tela") {
                        start(form, self.lists.clone(), ui.ctx().clone());
                    }
                    let cancel = ui.add_enabled(!form.working, outlined("Cancelar"));
                    close = cancel.clicked();
                    if form.working {
                        ui.spinner();
                        hint(ui, "Criando…");
                    }
                });
                if let Some(error) = &form.error {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(error)
                            .font(theme::mono(12.0))
                            .color(theme::danger()),
                    );
                }
            });
        });
        if close {
            self.form = None;
        }
    }
}

fn fields(ui: &mut Ui, form: &mut Form) {
    let spec = &mut form.spec;
    hint(ui, "Nome");
    ui.add(
        egui::TextEdit::singleline(&mut spec.name)
            .hint_text("ubuntu-teste")
            .desired_width(260.0),
    );
    ui.add_space(8.0);
    hint(ui, "Imagem de instalação (ISO)");
    ui.horizontal(|ui| {
        if ui.add(outlined("Escolher…")).clicked() {
            pick_iso(form.picked.clone(), ui.ctx().clone());
        }
        ui.add(
            egui::TextEdit::singleline(&mut spec.iso)
                .hint_text("/caminho/da/imagem.iso")
                .desired_width(f32::INFINITY),
        );
    });
    ui.add_space(10.0);
    egui::Grid::new("vm-create")
        .num_columns(2)
        .spacing([18.0, 8.0])
        .show(ui, |ui| {
            hint(ui, "Memória");
            ui.add(egui::Slider::new(&mut spec.memory_gb, 1..=form.max_memory_gb).suffix(" GB"));
            ui.end_row();
            hint(ui, "Processadores");
            ui.add(egui::Slider::new(&mut spec.cpus, 1..=form.max_cpus));
            ui.end_row();
            hint(ui, "Disco");
            ui.add(
                egui::Slider::new(&mut spec.disk_gb, 5..=2000)
                    .logarithmic(true)
                    .suffix(" GB"),
            );
            ui.end_row();
        });
    ui.add_space(6.0);
    hint(
        ui,
        "O disco começa pequeno e cresce conforme o uso. A rede padrão do libvirt é ligada se estiver parada.",
    );
}

fn start(form: &mut Form, lists: Arc<Mutex<super::Lists>>, ctx: egui::Context) {
    form.spec.name = form.spec.name.trim().to_string();
    form.spec.iso = form.spec.iso.trim().to_string();
    form.error = check(&form.spec).err();
    if form.error.is_some() {
        return;
    }
    form.working = true;
    let spec = form.spec.clone();
    let result = form.result.clone();
    std::thread::spawn(move || {
        let outcome = create(&spec).map_err(|err| format!("{err:#}"));
        publish(&lists, read_list());
        if let Ok(mut guard) = result.lock() {
            *guard = Some(outcome);
        }
        ctx.request_repaint();
    });
}

fn check(spec: &Spec) -> Result<(), String> {
    let valid = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    if !spec.name.starts_with(|c: char| c.is_ascii_alphanumeric()) || !spec.name.chars().all(valid)
    {
        return Err(
            "No nome, use letras sem acento, números, ponto, - e _ (sem espaço).".to_string(),
        );
    }
    if !spec.iso.starts_with('/') || !Path::new(&spec.iso).is_file() {
        return Err("Escolha a imagem ISO do sistema a instalar.".to_string());
    }
    Ok(())
}

fn create(spec: &Spec) -> anyhow::Result<()> {
    for program in ["virt-install", "qemu-img"] {
        if !proc::on_path(program) {
            anyhow::bail!(
                "Falta o programa {program}. Instale pelo gerenciador de pacotes; no Arch:\n\
                 sudo pacman -S {program}"
            );
        }
    }
    readable(&spec.iso)?;
    if look(&["net-info", "default"])?
        .lines()
        .any(|line| line.starts_with("Active:") && line.ends_with("no"))
    {
        virsh(&["net-start", "default"])?;
    }
    let args = install_args(spec);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    proc::run("virt-install", &refs)?;
    Ok(())
}

fn install_args(spec: &Spec) -> Vec<String> {
    let memory = (spec.memory_gb * 1024).to_string();
    let disk = format!("size={},format=qcow2", spec.disk_gb);
    super::vargs(&[
        "--connect",
        URI,
        "--name",
        &spec.name,
        "--memory",
        &memory,
        "--vcpus",
        &spec.cpus.to_string(),
        "--disk",
        &disk,
        "--cdrom",
        &spec.iso,
        "--osinfo",
        "detect=on,require=off",
        "--network",
        "network=default",
        "--graphics",
        "spice",
        "--noautoconsole",
    ])
}

/// O QEMU roda com outro usuário e precisa atravessar as pastas até a ISO; a
/// pasta pessoal costuma ser fechada para os outros.
#[cfg(unix)]
fn readable(iso: &str) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let Some(user) = ["libvirt-qemu", "qemu"]
        .into_iter()
        .find(|user| proc::run("id", &["-u", user]).is_ok())
    else {
        return Ok(());
    };
    for dir in Path::new(iso).ancestors().skip(1) {
        if std::fs::metadata(dir)?.permissions().mode() & 0o001 != 0 {
            continue;
        }
        let path = dir.display().to_string();
        let acl = proc::run("getfacl", &["-cp", "--", &path]).unwrap_or_default();
        if !acl_allows(&acl, user) {
            anyhow::bail!(
                "O libvirt não consegue abrir a ISO dentro de {path}. Mova a ISO para outra \
                 pasta ou deixe o libvirt atravessar esta (ele não passa a listar os arquivos):\n\
                 setfacl -m u:{user}:x '{path}'"
            );
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn readable(_iso: &str) -> anyhow::Result<()> {
    Ok(())
}

#[cfg_attr(not(unix), allow(dead_code))]
fn acl_allows(acl: &str, user: &str) -> bool {
    acl.lines()
        .filter_map(|line| line.strip_prefix(&format!("user:{user}:")))
        .any(|perms| {
            perms
                .split_whitespace()
                .next()
                .is_some_and(|p| p.ends_with('x'))
        })
}

/// Seletor de arquivos do desktop (zenity no GNOME, kdialog no KDE). Sem nenhum
/// dos dois, o caminho pode ser digitado.
fn pick_iso(slot: Slot<String>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let path = if proc::on_path("zenity") {
            proc::run(
                "zenity",
                &[
                    "--file-selection",
                    "--title=Escolher imagem ISO",
                    "--file-filter=Imagens ISO | *.iso *.ISO",
                ],
            )
        } else {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
            proc::run("kdialog", &["--getopenfilename", &home, "*.iso *.ISO"])
        };
        if let Ok(path) = path
            && let Ok(mut guard) = slot.lock()
        {
            *guard = Some(path.trim_end_matches('\n').to_string());
        }
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_bad_names_and_missing_iso() {
        let mut form = Form::new();
        form.spec.iso = "/nao/existe.iso".to_string();
        for bad in ["", "-c", "minha vm", "../x", "a,b"] {
            form.spec.name = bad.to_string();
            assert!(check(&form.spec).unwrap_err().contains("nome"), "{bad}");
        }
        form.spec.name = "deb-12.a".to_string();
        assert!(check(&form.spec).unwrap_err().contains("ISO"));
    }

    #[test]
    fn reads_the_traverse_permission() {
        let acl = "user::rwx\nuser:libvirt-qemu:--x\t#effective:--x\nother::---\n";
        assert!(acl_allows(acl, "libvirt-qemu"));
        assert!(!acl_allows("user::rwx\nother::---\n", "libvirt-qemu"));
        assert!(!acl_allows("user:libvirt-qemu:r--\n", "libvirt-qemu"));
    }
}
