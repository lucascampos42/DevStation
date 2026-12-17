//! Serviços de usuário (systemd --user): Playit.gg e Palworld Server.

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;

#[derive(Clone, Default)]
struct UnitStatus {
    name: &'static str,
    unit: &'static str,
    active: bool,
    state_text: String,
    pid: String,
    mem: String,
    logs: String,
    busy: bool,
    has_update: bool,
}

pub(crate) struct Services {
    units: Arc<Mutex<Vec<UnitStatus>>>,
    active: Arc<AtomicBool>,
    ctx: egui::Context,
    update_msg: Arc<Mutex<String>>,
}

impl Services {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let initial = vec![
            UnitStatus {
                name: "Playit.gg (VPN / Túnel)",
                unit: "playit.service",
                has_update: false,
                ..Default::default()
            },
            UnitStatus {
                name: "Palworld Dedicated Server",
                unit: "palworld.service",
                has_update: true,
                ..Default::default()
            },
        ];
        let units = Arc::new(Mutex::new(initial));
        let active = Arc::new(AtomicBool::new(false));
        let u = units.clone();
        let c = ctx.clone();
        super::poll(active.clone(), Duration::from_secs(3), move || {
            refresh_all(&u);
            c.request_repaint();
        });
        Self {
            units,
            active,
            ctx,
            update_msg: Arc::new(Mutex::new(String::new())),
        }
    }

    pub(crate) fn set_active(&self, on: bool) {
        self.active.store(on, Ordering::Relaxed);
    }

    pub(crate) fn refresh(&self) {
        let u = self.units.clone();
        let c = self.ctx.clone();
        std::thread::spawn(move || {
            refresh_all(&u);
            c.request_repaint();
        });
    }

    fn run_action(&self, unit: &'static str, action: &'static str) {
        let u = self.units.clone();
        let c = self.ctx.clone();
        std::thread::spawn(move || {
            if let Ok(mut list) = u.lock()
                && let Some(item) = list.iter_mut().find(|x| x.unit == unit)
            {
                item.busy = true;
            }
            c.request_repaint();
            let _ = Command::new("systemctl")
                .args(["--user", action, unit])
                .status();
            refresh_all(&u);
            if let Ok(mut list) = u.lock()
                && let Some(item) = list.iter_mut().find(|x| x.unit == unit)
            {
                item.busy = false;
            }
            c.request_repaint();
        });
    }

    fn update_palworld(&self) {
        let u = self.units.clone();
        let c = self.ctx.clone();
        let msg = self.update_msg.clone();
        std::thread::spawn(move || {
            if let Ok(mut list) = u.lock()
                && let Some(item) = list.iter_mut().find(|x| x.unit == "palworld.service")
            {
                item.busy = true;
            }
            if let Ok(mut m) = msg.lock() {
                *m = "Parando Palworld e atualizando via steamcmd...".to_string();
            }
            c.request_repaint();

            let _ = Command::new("systemctl")
                .args(["--user", "stop", "palworld.service"])
                .status();

            let out = Command::new("/srv/palworld/steamcmd/steamcmd.sh")
                .env("HOME", "/srv/palworld/home")
                .args([
                    "+force_install_dir",
                    "/srv/palworld/server",
                    "+login",
                    "anonymous",
                    "+app_update",
                    "2394010",
                    "validate",
                    "+quit",
                ])
                .output();

            let result_text = match out {
                Ok(o) if o.status.success() => "Palworld atualizado com sucesso!".to_string(),
                Ok(o) => format!(
                    "steamcmd terminou com erro ({}): {}",
                    o.status,
                    String::from_utf8_lossy(&o.stderr)
                        .lines()
                        .last()
                        .unwrap_or("")
                ),
                Err(e) => format!("Falha ao executar steamcmd: {e}"),
            };

            if let Ok(mut m) = msg.lock() {
                *m = result_text;
            }
            refresh_all(&u);
            if let Ok(mut list) = u.lock()
                && let Some(item) = list.iter_mut().find(|x| x.unit == "palworld.service")
            {
                item.busy = false;
            }
            c.request_repaint();
        });
    }

    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) {
        use crate::ui::widgets;

        let list = self.units.lock().map(|g| g.clone()).unwrap_or_default();
        let msg = self
            .update_msg
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        widgets::section_title(ui, "SERVIÇOS LOCAIS");
        if !msg.is_empty() {
            ui.colored_label(egui::Color32::from_rgb(120, 200, 255), &msg);
            ui.add_space(6.0);
        }

        for item in &list {
            widgets::hud_card(ui, |ui| {
                ui.horizontal(|ui| {
                    let (badge_txt, badge_fg, badge_bg) = if item.active {
                        (
                            "ATIVO",
                            egui::Color32::from_rgb(90, 235, 145),
                            egui::Color32::from_rgba_unmultiplied(40, 160, 90, 45),
                        )
                    } else {
                        (
                            "PARADO",
                            egui::Color32::from_rgb(240, 100, 100),
                            egui::Color32::from_rgba_unmultiplied(180, 50, 50, 45),
                        )
                    };
                    ui.strong(item.name);
                    widgets::pill(ui, badge_txt, badge_fg, badge_bg);
                    if !item.pid.is_empty() && item.pid != "0" {
                        widgets::hint(ui, &format!("PID {}", item.pid));
                    }
                    if !item.mem.is_empty() {
                        widgets::hint(ui, &item.mem);
                    }
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!item.busy, |ui| {
                        if !item.active && widgets::primary(ui, true, "Ligar") {
                            self.run_action(item.unit, "start");
                        }
                        if item.active && ui.add(widgets::outlined("Desligar")).clicked() {
                            self.run_action(item.unit, "stop");
                        }
                        if ui.add(widgets::outlined("Reiniciar")).clicked() {
                            self.run_action(item.unit, "restart");
                        }
                        if item.has_update && ui.add(widgets::outlined("Atualizar")).clicked() {
                            self.update_palworld();
                        }
                    });
                    if item.busy {
                        ui.spinner();
                    }
                });

                if !item.logs.is_empty() {
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new("Logs recentes")
                        .id_salt(item.unit)
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.monospace(&item.logs);
                        });
                }
            });
            ui.add_space(8.0);
        }
    }
}

fn refresh_all(units: &Arc<Mutex<Vec<UnitStatus>>>) {
    let unit_names: Vec<&'static str> = units
        .lock()
        .map(|g| g.iter().map(|u| u.unit).collect())
        .unwrap_or_default();

    for unit in unit_names {
        let out = Command::new("systemctl")
            .args([
                "--user",
                "show",
                unit,
                "-p",
                "ActiveState,SubState,MainPID,MemoryCurrent",
            ])
            .output();

        let mut active = false;
        let mut state_text = "desconhecido".to_string();
        let mut pid = String::new();
        let mut mem = String::new();

        if let Ok(o) = out {
            let txt = String::from_utf8_lossy(&o.stdout);
            let mut sub = String::new();
            for line in txt.lines() {
                if let Some(v) = line.strip_prefix("ActiveState=") {
                    active = v == "active";
                    state_text = v.to_string();
                } else if let Some(v) = line.strip_prefix("SubState=") {
                    sub = v.to_string();
                } else if let Some(v) = line.strip_prefix("MainPID=") {
                    pid = v.to_string();
                } else if let Some(v) = line.strip_prefix("MemoryCurrent=")
                    && let Ok(bytes) = v.parse::<u64>()
                    && bytes > 0
                    && bytes < u64::MAX
                {
                    mem = format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
                }
            }
            if !sub.is_empty() {
                state_text = format!("{state_text}/{sub}");
            }
        }

        let logs = Command::new("journalctl")
            .args([
                "--user",
                "-u",
                unit,
                "-n",
                "12",
                "--no-pager",
                "-o",
                "short-iso",
            ])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        if let Ok(mut list) = units.lock()
            && let Some(item) = list.iter_mut().find(|x| x.unit == unit)
        {
            item.active = active;
            item.state_text = state_text;
            item.pid = pid;
            item.mem = mem;
            item.logs = logs;
        }
    }
}
