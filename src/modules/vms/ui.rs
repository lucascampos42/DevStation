//! Lista de VMs à esquerda; detalhes e ações da selecionada à direita.

use eframe::egui;
use egui::{Align, Color32, Frame, Layout, Margin, Response, RichText, Sense, Ui, Vec2};

use super::{Action, Pending, Vm, Vms};
use crate::theme;
use crate::ui::modals::confirm;
use crate::ui::widgets::{hint, pill, primary, section_title};

const GROUP: &str = "sudo usermod -aG libvirt $USER";

impl Vms {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(request) = self.confirm.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.confirm = None;
                    match self.pending.take() {
                        Some(Pending::Action(name, action)) => self.run(name, action),
                        Some(Pending::Backup(name)) => self.backup(name),
                        Some(Pending::Command(name, label, args)) => {
                            self.run_command(name, label, args);
                        }
                        None => {}
                    }
                }
                Some(false) => {
                    self.confirm = None;
                    self.pending = None;
                }
                None => {}
            }
        }

        let lists = self.lists();
        if let Some(error) = &lists.error {
            missing(ui, error);
            return;
        }

        let mut pick = None;
        egui::Panel::left("vms-list")
            .resizable(true)
            .default_size(320.0)
            .min_size(260.0)
            .max_size(520.0)
            .frame(
                Frame::new()
                    .fill(theme::panel())
                    .inner_margin(Margin::symmetric(14, 12)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if primary(ui, self.form.is_none(), "Nova VM") {
                            self.form = Some(super::create::Form::new());
                        }
                        ui.add_space(12.0);
                        if lists.asks_password {
                            hint(
                                ui,
                                "Ligar, desligar e outras ações pedem senha porque seu usuário não está no grupo libvirt. Para não pedir mais, rode este comando e reinicie o computador:",
                            );
                            ui.label(RichText::new(GROUP).font(theme::mono(11.0)));
                            if ui.button("Copiar comando").clicked() {
                                ui.ctx().copy_text(GROUP.to_string());
                            }
                            ui.add_space(12.0);
                        }
                        if !lists.loaded {
                            faint(ui, "carregando…");
                        } else if lists.vms.is_empty() {
                            faint(ui, "Nenhuma VM ainda.");
                        }
                        for vm in &lists.vms {
                            let selected = self.selected.as_deref() == Some(vm.name.as_str());
                            if row(ui, vm, selected).clicked() {
                                pick = Some(vm.name.clone());
                            }
                            ui.add_space(2.0);
                        }
                    });
            });
        if let Some(name) = pick {
            // Criando, o formulário fica: é ele que mostra o resultado.
            if self.form.as_ref().is_some_and(|form| !form.working()) {
                self.form = None;
            }
            self.select(&name);
        }

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::bg())
                    .inner_margin(Margin::symmetric(28, 18)),
            )
            .show(ui, |ui| {
                if self.form.is_some() {
                    self.create_ui(ui);
                    return;
                }
                let Some(vm) = self
                    .selected
                    .as_ref()
                    .and_then(|name| lists.vms.iter().find(|vm| &vm.name == name))
                    .cloned()
                else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(80.0);
                        ui.label(
                            RichText::new("Nenhuma VM selecionada")
                                .font(theme::display(19.0))
                                .color(theme::dim()),
                        );
                        faint(ui, "Escolha uma máquina na lista.");
                    });
                    return;
                };
                self.detail_ui(ui, &vm);
            });
    }

    fn detail_ui(&mut self, ui: &mut Ui, vm: &Vm) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&vm.name)
                    .font(theme::display(21.0))
                    .color(theme::text()),
            );
            ui.add_space(8.0);
            pill(
                ui,
                &state_label(&vm.state),
                state_color(vm),
                theme::accent_soft(),
            );
        });
        ui.add_space(12.0);

        let autostart_on = self
            .detail
            .lock()
            .ok()
            .and_then(|guard| {
                let detail = guard.as_ref().filter(|detail| detail.name == vm.name)?;
                Some(detail.autostart)
            })
            .unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            if vm.running() {
                if button(ui, "Desligar", false)
                    .on_hover_text("Pede ao sistema da VM para desligar")
                    .clicked()
                {
                    self.ask(&vm.name, Action::Shutdown);
                }
                if button(ui, "Reiniciar", false).clicked() {
                    self.ask(&vm.name, Action::Reboot);
                }
                if button(ui, "Desligar à força", true)
                    .on_hover_text("Corta a energia da VM (pede confirmação)")
                    .clicked()
                {
                    self.ask(&vm.name, Action::Destroy);
                }
                if button(ui, "Abrir tela", false).clicked() {
                    self.say(Some(super::open_console(&vm.name)));
                }
            } else {
                if button(ui, "Ligar", false).clicked() {
                    self.ask(&vm.name, Action::Start);
                }
                if vm.state == "paused" && button(ui, "Desligar à força", true).clicked() {
                    self.ask(&vm.name, Action::Destroy);
                }
            }
            let backup = ui
                .add_enabled_ui(vm.off(), |ui| button(ui, "Fazer backup", false))
                .inner
                .on_disabled_hover_text("Desligue a VM para fazer backup");
            if backup.clicked() {
                self.ask_backup(&vm.name);
            }
            if button(ui, "Snapshot", false)
                .on_hover_text("Guarda o estado atual da VM e permite voltar depois")
                .clicked()
            {
                self.ask_snapshot_create(&vm.name);
            }
            let autostart = if autostart_on {
                "Desativar autostart"
            } else {
                "Ativar autostart"
            };
            if button(ui, autostart, false)
                .on_hover_text("Iniciar esta VM junto com o computador (virsh autostart)")
                .clicked()
            {
                self.ask_autostart(&vm.name, !autostart_on);
            }
        });
        if let Some(message) = self.message.lock().ok().and_then(|g| g.clone()) {
            ui.add_space(8.0);
            ui.label(
                RichText::new(message)
                    .font(theme::mono(11.5))
                    .color(theme::dim()),
            );
        }
        ui.add_space(16.0);

        let detail = self
            .detail
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|d| d.name == vm.name);
        let Some(detail) = detail else {
            faint(ui, "carregando detalhes…");
            return;
        };

        section_title(ui, "Detalhes");
        egui::Grid::new("vm-info")
            .num_columns(2)
            .spacing([18.0, 5.0])
            .show(ui, |ui| {
                for key in [
                    "CPU(s)",
                    "Max memory",
                    "Used memory",
                    "OS Type",
                    "Autostart",
                    "Persistent",
                ] {
                    if let Some((_, value)) = detail.info.iter().find(|(k, _)| k == key) {
                        ui.label(RichText::new(translate(key)).color(theme::faint()));
                        ui.label(RichText::new(value).font(theme::mono(12.0)));
                        ui.end_row();
                    }
                }
                if !detail.addresses.is_empty() {
                    ui.label(RichText::new("IP").color(theme::faint()));
                    ui.label(RichText::new(detail.addresses.join(", ")).font(theme::mono(12.0)));
                    ui.end_row();
                }
            });
        ui.add_space(14.0);
        section_title(ui, "Discos");
        if detail.disks.is_empty() {
            faint(ui, "nenhum disco em arquivo");
        }
        for (target, source) in &detail.disks {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(target)
                        .font(theme::mono(11.5))
                        .color(theme::faint()),
                );
                ui.label(RichText::new(source).font(theme::mono(11.5)));
            });
        }

        ui.add_space(14.0);
        let name = vm.name.clone();
        let snapshots = detail.snapshots.clone();
        section_title(ui, "Snapshots");
        if snapshots.is_empty() {
            faint(ui, "nenhum snapshot desta VM");
        }
        let mut revert = None;
        let mut delete = None;
        for snapshot in &snapshots {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(snapshot)
                        .font(theme::mono(11.5))
                        .color(theme::text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, "Apagar", true).clicked() {
                        delete = Some(snapshot.clone());
                    }
                    if button(ui, "Reverter", false)
                        .on_hover_text("Volta o disco ao estado deste snapshot")
                        .clicked()
                    {
                        revert = Some(snapshot.clone());
                    }
                });
            });
            ui.add_space(2.0);
        }
        if let Some(snapshot) = revert {
            self.ask_snapshot_revert(&name, &snapshot);
        }
        if let Some(snapshot) = delete {
            self.ask_snapshot_delete(&name, &snapshot);
        }
    }
}

fn translate(key: &str) -> &str {
    match key {
        "CPU(s)" => "vCPUs",
        "Max memory" => "Memória máxima",
        "Used memory" => "Memória em uso",
        "OS Type" => "Tipo",
        "Autostart" => "Liga com o host",
        "Persistent" => "Persistente",
        other => other,
    }
}

fn state_label(state: &str) -> String {
    match state {
        "running" => "ligada".to_string(),
        "shut off" => "desligada".to_string(),
        "paused" => "pausada".to_string(),
        "in shutdown" => "desligando".to_string(),
        other => other.to_string(),
    }
}

fn state_color(vm: &Vm) -> Color32 {
    if vm.running() {
        theme::accent()
    } else if vm.off() {
        theme::faint()
    } else {
        theme::dim()
    }
}

fn missing(ui: &mut Ui, error: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(70.0);
        ui.label(
            RichText::new("libvirt indisponível")
                .font(theme::display(20.0))
                .color(theme::dim()),
        );
        ui.add_space(6.0);
        faint(ui, error);
        ui.add_space(14.0);
        ui.label(
            RichText::new(
                "sudo pacman -S libvirt virt-manager virt-install qemu-desktop dnsmasq\n\
                 sudo systemctl enable --now libvirtd\n\
                 sudo usermod -aG libvirt $USER   # e entre de novo na sessão",
            )
            .font(theme::mono(12.0))
            .color(theme::text()),
        );
    });
}

fn faint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::ui(12.5))
            .color(theme::faint()),
    );
}

fn button(ui: &mut Ui, label: &str, danger: bool) -> Response {
    let color = if danger {
        theme::danger()
    } else {
        theme::text()
    };
    ui.add(
        egui::Button::new(RichText::new(label).font(theme::ui(12.5)).color(color))
            .corner_radius(8)
            .min_size(Vec2::new(0.0, 28.0)),
    )
}

fn row(ui: &mut Ui, vm: &Vm, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected {
        ui.painter().rect_filled(rect, 8.0, theme::hover());
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, theme::hover().gamma_multiply(0.55));
    }
    ui.painter().circle_filled(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        4.0,
        state_color(vm),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        crate::format::elide(&vm.name, 32),
        theme::ui(13.0),
        theme::text(),
    );
    ui.painter().text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        state_label(&vm.state),
        theme::mono(10.5),
        theme::faint(),
    );
    response
}
