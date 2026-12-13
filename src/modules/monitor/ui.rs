//! Cartões do Monitor em uma grade de três linhas: métricas no topo, I/O no
//! meio e detalhe embaixo.

use std::collections::VecDeque;

use eframe::egui;
use egui::{Align, Color32, Frame, Label, Layout, Margin, RichText, Sense, Stroke, Ui};

use super::{CpuInfo, HISTORY, Monitor, Snapshot, pct};
use crate::format::{elide, fmt_bytes, fmt_rate};
use crate::theme;
use crate::ui::modals::{ConfirmRequest, confirm};

const GAP: f32 = 16.0;
const ROW_H: f32 = 268.0;
/// Processos e Portas: mesma quantidade de linhas e o mesmo ritmo vertical.
const LIST_ROWS: usize = 8;
const LIST_ROW_H: f32 = 18.0;
const LIST_SPACING: [f32; 2] = [12.0, 4.0];

impl Monitor {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let snap = self.latest().unwrap_or_default();
        let ctx = ui.ctx().clone();
        if let Some(request) = self.smart_request.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.smart_request = None;
                    if let Some(device) = self.smart_device.take() {
                        self.run_smart(&ctx, device);
                    }
                }
                Some(false) => {
                    self.smart_request = None;
                    self.smart_device = None;
                }
                None => {}
            }
        }

        backdrop(ui.painter(), ui.max_rect());
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 18,
                        bottom: 22,
                    })
                    .show(ui, |ui| {
                        if let Some(error) = &snap.error {
                            card(ui, ui.available_width(), 90.0, |ui| {
                                head(ui, "Monitor", None);
                                ui.label(
                                    RichText::new(error)
                                        .font(theme::ui(13.0))
                                        .color(theme::danger()),
                                );
                            });
                            return;
                        }

                        // Grade uniforme: três colunas iguais e linhas da mesma altura.
                        let total = ui.available_width();
                        let col = ((total - GAP * 2.0) / 3.0).floor();
                        let last = total - GAP * 2.0 - col * 2.0;
                        ui.horizontal_top(|ui| {
                            cpu_card(ui, col, ROW_H, &snap, &self.cpu_hist, &mut self.show_cores);
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            mem_card(ui, col, ROW_H, &snap, &self.mem_hist);
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            gpu_card(ui, last, ROW_H, &snap, &mut self.gpu_selected);
                        });

                        ui.add_space(GAP - ui.spacing().item_spacing.y);
                        ui.horizontal_top(|ui| {
                            net_card(
                                ui,
                                col,
                                ROW_H,
                                &snap,
                                &self.rx_hist,
                                &self.tx_hist,
                                &mut self.show_net,
                            );
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            disks_card(ui, col, ROW_H, &snap, &mut self.show_smart);
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            temps_card(ui, last, ROW_H, &snap);
                        });

                        ui.add_space(GAP - ui.spacing().item_spacing.y);
                        // Portas vêm do `ss` ou do `netstat`; no macOS não há cartão.
                        let mut kill = None;
                        self.forget_dead_target(&snap);
                        if cfg!(any(target_os = "linux", windows)) {
                            let half = ((total - GAP) / 2.0).floor();
                            ui.horizontal_top(|ui| {
                                procs_card(ui, half, ROW_H, &snap, &mut self.show_procs);
                                ui.add_space(GAP - ui.spacing().item_spacing.x);
                                kill = ports_card(
                                    ui,
                                    total - GAP - half,
                                    ROW_H,
                                    &snap,
                                    &mut self.show_ports,
                                    self.confirm_kill,
                                    self.force_kill,
                                    self.kill_msg.as_deref(),
                                );
                            });
                        } else {
                            procs_card(ui, total, ROW_H, &snap, &mut self.show_procs);
                        }
                        if let Some(pid) = kill {
                            self.apply_kill(pid);
                        }

                        if self.show_procs || self.show_ports {
                            self.detail_windows(ui.ctx(), &snap);
                        }

                        if self.show_cores {
                            cores_window(ui.ctx(), &snap, &mut self.show_cores);
                        }
                        if self.show_net {
                            net_window(ui.ctx(), &snap, &mut self.show_net);
                        }
                        if self.show_smart {
                            let ask = self.smart_window(ui.ctx(), &snap);
                            if let Some(device) = ask {
                                self.ask_smart(device);
                            }
                        }
                    });
            });
    }
}

/// Malha fina de pontos atrás dos cartões.
fn backdrop(painter: &egui::Painter, rect: egui::Rect) {
    const STEP: f32 = 22.0;
    let color = theme::accent().gamma_multiply(0.16);
    let mut mesh = egui::Mesh::default();
    let mut y = rect.top() + STEP / 2.0;
    while y < rect.bottom() {
        let mut x = rect.left() + STEP / 2.0;
        while x < rect.right() {
            let dot = egui::Rect::from_center_size(egui::pos2(x, y), egui::Vec2::splat(1.4));
            mesh.add_colored_rect(dot, color);
            x += STEP;
        }
        y += STEP;
    }
    painter.add(mesh);
}

/// Fundo do cartão: brilho por fora, luz da cor de destaque descendo do topo e
/// um traço aceso na borda de cima.
fn card_backdrop(painter: &egui::Painter, rect: egui::Rect) -> Vec<egui::Shape> {
    const REACH: f32 = 90.0;
    let accent = theme::accent();
    let halo = egui::Shadow {
        offset: [0, 0],
        blur: 18,
        spread: 0,
        color: accent.gamma_multiply(0.16),
    };
    // Começa do zero abaixo do raio: a malha não tem canto arredondado.
    let top = rect.top() + 10.0;
    let mut wash = egui::Mesh::default();
    for (y, strength) in [(top, 0.0), (top + 26.0, 0.08), (top + REACH, 0.0)] {
        let color = accent.gamma_multiply(strength);
        wash.colored_vertex(egui::pos2(rect.left() + 1.0, y), color);
        wash.colored_vertex(egui::pos2(rect.right() - 1.0, y), color);
    }
    for i in [0, 2] {
        wash.add_triangle(i, i + 1, i + 2);
        wash.add_triangle(i + 1, i + 2, i + 3);
    }
    let lit = (rect.left() + 26.0)..=(rect.left() + 26.0 + rect.width() * 0.22);
    vec![
        halo.as_shape(rect, 10).into(),
        egui::Shape::rect_filled(rect, 10.0, theme::raised()),
        egui::Shape::mesh(wash),
        egui::epaint::RectShape::stroke(
            rect,
            10.0,
            Stroke::new(1.0, accent.gamma_multiply(0.22)),
            egui::StrokeKind::Inside,
        )
        .into(),
        egui::Shape::hline(
            lit,
            painter.round_to_pixel_center(rect.top()),
            Stroke::new(2.0, accent),
        ),
    ]
}

fn card(ui: &mut Ui, width: f32, height: f32, body: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        Layout::top_down(Align::Min),
        |ui| {
            let behind = ui.painter().add(egui::Shape::Noop);
            let frame_resp = Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                ui.set_width((width - 32.0).max(40.0));
                ui.set_height((height - 34.0).max(20.0));
                body(ui);
            });
            let rect = frame_resp.response.rect;
            let backdrop = card_backdrop(ui.painter(), rect);
            ui.painter().set(behind, egui::Shape::Vec(backdrop));
            crate::ui::widgets::brackets(ui.painter(), rect, 10.0);
        },
    );
}

#[derive(Clone, Copy)]
enum CardIcon {
    Cpu,
    Mem,
    Gpu,
}

fn draw_card_icon(painter: &egui::Painter, c: egui::Pos2, icon: CardIcon, color: Color32) {
    let stroke = Stroke::new(1.2, color);
    match icon {
        CardIcon::Cpu => {
            let core = egui::Rect::from_center_size(c, egui::vec2(7.0, 7.0));
            painter.rect_stroke(core, 1.5, stroke, egui::StrokeKind::Middle);
            for d in [-2.0_f32, 2.0] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + d, core.top()),
                        egui::pos2(c.x + d, core.top() - 2.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        egui::pos2(c.x + d, core.bottom()),
                        egui::pos2(c.x + d, core.bottom() + 2.0),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        egui::pos2(core.left(), c.y + d),
                        egui::pos2(core.left() - 2.0, c.y + d),
                    ],
                    stroke,
                );
                painter.line_segment(
                    [
                        egui::pos2(core.right(), c.y + d),
                        egui::pos2(core.right() + 2.0, c.y + d),
                    ],
                    stroke,
                );
            }
        }
        CardIcon::Mem => {
            let stick = egui::Rect::from_center_size(c, egui::vec2(11.0, 6.5));
            painter.rect_stroke(stick, 1.0, stroke, egui::StrokeKind::Middle);
            for dx in [-3.0_f32, 0.0, 3.0] {
                painter.line_segment(
                    [
                        egui::pos2(c.x + dx, stick.bottom()),
                        egui::pos2(c.x + dx, stick.bottom() + 2.0),
                    ],
                    stroke,
                );
            }
        }
        CardIcon::Gpu => {
            let body = egui::Rect::from_center_size(c, egui::vec2(12.0, 8.0));
            painter.rect_stroke(body, 1.5, stroke, egui::StrokeKind::Middle);
            painter.circle_stroke(c - egui::vec2(1.5, 0.0), 2.2, stroke);
            painter.circle_filled(c + egui::vec2(3.0, 0.0), 1.0, color);
        }
    }
}

/// Título do cartão com um valor curto alinhado à direita.
fn head(ui: &mut Ui, title: &str, right: Option<&str>) {
    head_icon(ui, None, title, right);
}

fn head_icon(ui: &mut Ui, icon: Option<CardIcon>, title: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(13.0, 13.0), Sense::hover());
            draw_card_icon(ui.painter(), rect.center(), icon, theme::accent());
        }
        ui.label(
            RichText::new(title.to_uppercase())
                .font(theme::ui(11.0))
                .color(theme::faint()),
        );
        if let Some(right) = right {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(right)
                        .font(theme::mono(10.5))
                        .color(theme::faint()),
                );
            });
        }
    });
    ui.add_space(6.0);
}

/// Cabeçalho com um botão "Detalhes" que abre a janela completa.
fn head_more(ui: &mut Ui, title: &str, right: &str, open: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title.to_uppercase())
                .font(theme::ui(11.0))
                .color(theme::faint()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if pill(ui, "Detalhes").clicked() {
                *open = true;
            }
            ui.add(
                Label::new(
                    RichText::new(right)
                        .font(theme::mono(10.5))
                        .color(theme::faint()),
                )
                .truncate(),
            );
        });
    });
    ui.add_space(6.0);
}

fn pill(ui: &mut Ui, label: &str) -> egui::Response {
    pill_colored(ui, label, theme::accent(), theme::accent_soft())
}

fn pill_colored(ui: &mut Ui, label: &str, fg: Color32, bg: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).font(theme::ui(11.5)).color(fg))
            .fill(theme::lit(ui, bg))
            .stroke(Stroke::NONE)
            .corner_radius(7)
            .small(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl Monitor {
    /// Janela de saúde SMART: um botão por disco físico. Devolve o dispositivo
    /// que o usuário pediu para consultar.
    fn smart_window(&mut self, ctx: &egui::Context, snap: &Snapshot) -> Option<String> {
        // Montagens virtuais (fuse, overlay) não têm disco para consultar.
        let disks: Vec<PhysicalDisk> = physical_disks(&snap.disks)
            .into_iter()
            .filter(|disk| std::path::Path::new("/sys/block").join(&disk.name).exists())
            .collect();
        let result = self.smart.lock().ok().and_then(|guard| guard.clone());
        let mut ask = None;
        egui::Window::new("Saúde SMART")
            .id(egui::Id::unique("monitor-smart-window"))
            .open(&mut self.show_smart)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Lê o veredito do próprio disco (smartctl). Precisa de smartctl \
                         instalado e pede senha a cada disco.",
                    )
                    .font(theme::ui(12.0))
                    .color(theme::dim()),
                );
                ui.add_space(8.0);
                if disks.is_empty() {
                    small(ui, "nenhum disco físico encontrado");
                    return;
                }
                for disk in &disks {
                    let device = format!("/dev/{}", disk.name);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&device)
                                .font(theme::mono(12.0))
                                .color(theme::text()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pill(ui, "Verificar").clicked() {
                                ask = Some(device.clone());
                            }
                        });
                    });
                    if let Some((_, text)) = result.as_ref().filter(|(seen, _)| *seen == device) {
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(text)
                                    .font(theme::mono(11.0))
                                    .color(theme::dim()),
                            );
                        });
                    }
                    ui.add_space(4.0);
                }
            });
        ask
    }

    fn ask_smart(&mut self, device: String) {
        self.smart_request = Some(ConfirmRequest {
            heading: "Ler a saúde SMART deste disco?".to_string(),
            body: format!(
                "Roda `smartctl -H {device}` como administrador (pkexec) e mostra o veredito \
                 do próprio disco.\n\nSó leitura: nada é alterado no disco."
            ),
            action: "Verificar".to_string(),
            danger: false,
        });
        self.smart_device = Some(device);
    }

    fn run_smart(&mut self, ctx: &egui::Context, device: String) {
        let slot = self.smart.clone();
        let ctx = ctx.clone();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some((device.clone(), "consultando…".to_string()));
        }
        std::thread::spawn(move || {
            let text = match crate::proc::output("pkexec", &["smartctl", "-H", &device]) {
                // Disco com problema faz o smartctl sair com erro: o veredito vale mais
                // que o código de saída.
                Ok(out) => match smart_verdict(&String::from_utf8_lossy(&out.stdout)) {
                    Some(verdict) => verdict,
                    None if out.status.success() => "sem veredito na saída do smartctl".to_string(),
                    None => format!(
                        "smartctl indisponível ou cancelado: {:#}",
                        crate::proc::failure(&out)
                    ),
                },
                Err(err) => format!("smartctl indisponível ou cancelado: {err:#}"),
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((device, text));
            }
            ctx.request_repaint();
        });
    }

    fn detail_windows(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let mut target = None;
        if self.show_procs {
            let confirm = self.confirm_kill;
            let force = self.force_kill;
            let msg = self.kill_msg.clone();
            detail_window(
                ctx,
                "Processos",
                &mut self.show_procs,
                msg.as_deref(),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.proc_filter)
                                .hint_text("filtrar por nome ou comando")
                                .font(theme::mono(11.5))
                                .desired_width(260.0),
                        );
                        ui.selectable_value(&mut self.proc_sort_mem, false, "CPU");
                        ui.selectable_value(&mut self.proc_sort_mem, true, "Memória");
                    });
                    ui.add_space(6.0);
                    let needle = self.proc_filter.trim().to_lowercase();
                    let mut list: Vec<&super::ProcInfo> = snap
                        .procs
                        .iter()
                        .filter(|process| {
                            needle.is_empty()
                                || process.name.to_lowercase().contains(&needle)
                                || process.cmd.to_lowercase().contains(&needle)
                        })
                        .collect();
                    if self.proc_sort_mem {
                        list.sort_by_key(|a| std::cmp::Reverse(a.memory));
                    } else {
                        list.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
                    }
                    ui.label(
                        RichText::new(format!("{} de {} processos", list.len(), snap.procs.len()))
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    );
                    egui::Grid::new("procs-detail")
                        .num_columns(6)
                        .striped(true)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            for title in ["PID", "NOME", "COMANDO", "CPU", "MEM", ""] {
                                ui.label(
                                    RichText::new(title)
                                        .font(theme::mono(10.0))
                                        .color(theme::faint()),
                                );
                            }
                            ui.end_row();
                            for process in list {
                                ui.label(
                                    RichText::new(process.pid.to_string())
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                );
                                ui.label(RichText::new(&process.name).font(theme::ui(12.0)));
                                let cmd_text = if process.cmd.is_empty() {
                                    "—".to_string()
                                } else {
                                    elide(&process.cmd, 72)
                                };
                                let cmd_resp = ui.label(
                                    RichText::new(cmd_text)
                                        .font(theme::mono(10.5))
                                        .color(theme::dim()),
                                );
                                if !process.cmd.is_empty() {
                                    cmd_resp.on_hover_text(&process.cmd);
                                }
                                right(ui, &format!("{:.1}%", process.cpu));
                                right(ui, &fmt_bytes(process.memory));
                                if kill_button(ui, process.pid, confirm, force, "Encerrar") {
                                    target = Some(process.pid);
                                }
                                ui.end_row();
                            }
                        });
                },
            );
        }
        if self.show_ports {
            let confirm = self.confirm_kill;
            let force = self.force_kill;
            let msg = self.kill_msg.clone();
            detail_window(
                ctx,
                "Portas em escuta",
                &mut self.show_ports,
                msg.as_deref(),
                |ui| {
                    egui::Grid::new("ports-detail")
                        .num_columns(5)
                        .striped(true)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            for title in ["PORTA", "PROTO", "ENDEREÇO", "PROCESSO", ""] {
                                ui.label(
                                    RichText::new(title)
                                        .font(theme::mono(10.0))
                                        .color(theme::faint()),
                                );
                            }
                            ui.end_row();
                            for port in &snap.ports {
                                ui.label(
                                    RichText::new(port.port.to_string()).font(theme::mono(11.0)),
                                );
                                ui.label(
                                    RichText::new(&port.proto)
                                        .font(theme::mono(10.5))
                                        .color(theme::dim()),
                                );
                                ui.label(
                                    RichText::new(&port.address)
                                        .font(theme::mono(10.5))
                                        .color(theme::faint()),
                                );
                                let name = if port.process.is_empty() {
                                    "—"
                                } else {
                                    &port.process
                                };
                                ui.label(
                                    RichText::new(if port.pid > 0 {
                                        format!("{name} ({})", port.pid)
                                    } else {
                                        name.to_string()
                                    })
                                    .font(theme::mono(11.0))
                                    .color(theme::dim()),
                                );
                                if port.pid == 0 {
                                    // ss só mostra o dono de sockets do próprio usuário.
                                    ui.label(
                                        RichText::new("sem permissão")
                                            .font(theme::ui(11.0))
                                            .color(theme::faint()),
                                    );
                                } else if kill_button(ui, port.pid, confirm, force, "Liberar") {
                                    target = Some(port.pid);
                                }
                                ui.end_row();
                            }
                        });
                },
            );
        }
        if let Some(pid) = target {
            self.apply_kill(pid);
        }
        if !self.show_procs && !self.show_ports {
            self.confirm_kill = None;
            self.force_kill = None;
            self.kill_msg = None;
        }
    }

    /// Processo que sumiu da lista: o próximo a usar o mesmo PID não herda o "Forçar".
    fn forget_dead_target(&mut self, snap: &Snapshot) {
        let alive = |pid: &u32| {
            snap.procs.iter().any(|process| process.pid == *pid)
                || snap.ports.iter().any(|port| port.pid == *pid)
        };
        self.confirm_kill = self.confirm_kill.filter(alive);
        self.force_kill = self.force_kill.filter(alive);
    }

    /// 1º clique arma; 2º manda SIGTERM; 3º (se ainda vivo) manda SIGKILL.
    fn apply_kill(&mut self, pid: u32) {
        if self.force_kill == Some(pid) {
            self.force_kill = None;
            self.confirm_kill = None;
            self.kill_msg = Some(match crate::proc::force_kill(pid) {
                Ok(_) => format!("SIGKILL enviado ao PID {pid}"),
                Err(err) => format!("Falha ao forçar {pid}: {err}"),
            });
        } else if self.confirm_kill == Some(pid) {
            self.confirm_kill = None;
            self.kill_msg = Some(match crate::proc::terminate(pid) {
                Ok(_) => {
                    self.force_kill = Some(pid);
                    format!("SIGTERM enviado ao PID {pid}; use Forçar se continuar")
                }
                Err(err) => format!("Falha ao encerrar {pid}: {err}"),
            });
        } else {
            self.confirm_kill = Some(pid);
            self.force_kill = None;
            self.kill_msg = None;
        }
    }
}

/// Linhas do veredito na saída do `smartctl -H`.
fn smart_verdict(raw: &str) -> Option<String> {
    let lines: Vec<&str> = raw
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            lower.contains("result") || lower.contains("health status")
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn detail_window(
    ctx: &egui::Context,
    title: &str,
    open: &mut bool,
    msg: Option<&str>,
    body: impl FnOnce(&mut Ui),
) {
    let screen = ctx.input(|i| i.content_rect().size());
    let width = (screen.x * 0.76).clamp(640.0, 1180.0);
    let height = (screen.y * 0.78).clamp(480.0, 820.0);
    egui::Window::new(title)
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(width)
        .default_height(height)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            if let Some(msg) = msg {
                ui.label(
                    RichText::new(msg)
                        .font(theme::mono(11.0))
                        .color(theme::dim()),
                );
                ui.add_space(6.0);
            }
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, body);
        });
}

/// Primeiro clique arma, segundo confirma e o terceiro força: devolve true em todos.
fn kill_button(
    ui: &mut Ui,
    pid: u32,
    confirm: Option<u32>,
    force: Option<u32>,
    label: &str,
) -> bool {
    if confirm == Some(pid) {
        pill_colored(ui, "Confirmar?", Color32::WHITE, theme::danger()).clicked()
    } else if force == Some(pid) {
        pill_colored(ui, "Forçar", Color32::WHITE, theme::danger())
            .on_hover_text("Mata na hora (SIGKILL); o processo não salva nada")
            .clicked()
    } else {
        pill_colored(ui, label, theme::danger(), theme::hover()).clicked()
    }
}

fn small(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::mono(11.0))
            .color(theme::faint()),
    );
}

fn big(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).font(theme::display(30.0)).color(color));
}

fn mid(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).font(theme::display(20.0)).color(color));
}

fn value_color(fraction: f32) -> Color32 {
    if fraction >= 90.0 {
        theme::danger()
    } else {
        theme::text()
    }
}

/// Barra de segmentos: os acesos vão clareando até a ponta.
fn bar(ui: &mut Ui, fraction: f32) {
    const STEP: f32 = 6.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), Sense::hover());
    let fraction = fraction.clamp(0.0, 1.0);
    let count = (rect.width() / STEP).floor().max(1.0) as usize;
    let on = lit_segments(fraction, count);
    let color = load_color(fraction);
    let mut mesh = egui::Mesh::default();
    for i in 0..count {
        let min = egui::pos2(rect.left() + i as f32 * STEP, rect.top());
        let segment = egui::Rect::from_min_size(min, egui::vec2(STEP - 2.0, rect.height()));
        let fill = if i < on {
            color.gamma_multiply(0.45 + 0.55 * (i + 1) as f32 / on as f32)
        } else {
            theme::hover()
        };
        mesh.add_colored_rect(segment, fill);
    }
    ui.painter().add(mesh);
}

/// Segmentos acesos: qualquer uso acima de zero acende ao menos um.
fn lit_segments(fraction: f32, count: usize) -> usize {
    ((fraction.clamp(0.0, 1.0) * count as f32).ceil() as usize).min(count)
}

fn load_color(fraction: f32) -> Color32 {
    if fraction >= 0.9 {
        theme::danger()
    } else {
        theme::accent()
    }
}

/// Medidor circular de 270° com o valor no centro. `None`: sem leitura.
fn gauge(ui: &mut Ui, size: f32, percent: Option<f32>) {
    const START: f32 = 135.0;
    const SWEEP: f32 = 270.0;
    const TICKS: usize = 36;
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let at = |degrees: f32, radius: f32| center + egui::Vec2::angled(degrees.to_radians()) * radius;
    let outer = size / 2.0 - 2.0;
    let fraction = percent.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0;
    let color = load_color(fraction);
    let on = lit_segments(fraction, TICKS);
    for i in 0..TICKS {
        let degrees = START + SWEEP * (i as f32 + 0.5) / TICKS as f32;
        let line = [at(degrees, outer - size * 0.09), at(degrees, outer)];
        if i < on {
            painter.line_segment(line, Stroke::new(5.0, color.gamma_multiply(0.16)));
            let strength = 0.45 + 0.55 * (i + 1) as f32 / on as f32;
            painter.line_segment(line, Stroke::new(2.2, color.gamma_multiply(strength)));
        } else {
            painter.line_segment(line, Stroke::new(2.2, theme::hover()));
        }
    }
    let arc = |from: f32, to: f32| -> Vec<egui::Pos2> {
        (0..=40)
            .map(|i| at(from + (to - from) * i as f32 / 40.0, outer - size * 0.15))
            .collect()
    };
    painter.line(
        arc(START, START + SWEEP),
        Stroke::new(1.0, theme::hairline()),
    );
    if fraction > 0.0 {
        painter.line(
            arc(START, START + SWEEP * fraction),
            Stroke::new(1.6, color),
        );
    }
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        percent.map_or_else(|| "N/A".to_string(), |value| format!("{value:.0}%")),
        theme::display(size * 0.23),
        percent.map_or(theme::faint(), value_color),
    );
}

/// Lado do medidor: encolhe na janela estreita para as leituras caberem.
fn gauge_size(ui: &Ui, wanted: f32) -> f32 {
    wanted.min(ui.available_width() * 0.4)
}

/// Linha "RÓTULO ……… valor" ao lado do medidor.
fn readout(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.set_height(16.0);
        ui.label(header(label));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(Label::new(mono(value.to_string(), color)).truncate());
        });
    });
}

/// Medidor à esquerda e leituras à direita, centradas na altura dele.
fn gauge_row(
    ui: &mut Ui,
    wanted: f32,
    percent: Option<f32>,
    rows: usize,
    readouts: impl FnOnce(&mut Ui),
) {
    ui.horizontal_top(|ui| {
        let size = gauge_size(ui, wanted);
        gauge(ui, size, percent);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().interact_size.y = 16.0;
            ui.spacing_mut().item_spacing.y = 4.0;
            let used = rows as f32 * 20.0 - 4.0;
            ui.add_space(((size - used) / 2.0).max(0.0));
            readouts(ui);
        });
    });
}

fn spark_points(rect: egui::Rect, data: &VecDeque<f32>, max: f32) -> Vec<egui::Pos2> {
    let step = rect.width() / (HISTORY - 1) as f32;
    let offset = (HISTORY - data.len()) as f32 * step;
    data.iter()
        .enumerate()
        .map(|(i, value)| {
            let x = rect.left() + offset + i as f32 * step;
            let y = rect.bottom() - 1.0 - (value / max).clamp(0.0, 1.0) * (rect.height() - 2.0);
            egui::pos2(x, y)
        })
        .collect()
}

fn spark_grid(painter: &egui::Painter, rect: egui::Rect) {
    let grid_stroke = Stroke::new(1.0, theme::hairline().gamma_multiply(0.45));
    for frac in [0.25_f32, 0.5, 0.75] {
        let y = rect.bottom() - rect.height() * frac;
        painter.hline(rect.x_range(), y, grid_stroke);
    }
    painter.hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, theme::hairline()),
    );
}

fn draw_spark_series(
    painter: &egui::Painter,
    points: &[egui::Pos2],
    bottom: f32,
    color: Color32,
    width: f32,
) {
    area(painter, points, bottom, color);
    painter.add(egui::Shape::line(
        points.to_vec(),
        Stroke::new(width + 2.6, color.gamma_multiply(0.14)),
    ));
    painter.add(egui::Shape::line(
        points.to_vec(),
        Stroke::new(width, color),
    ));
    if let Some(last) = points.last() {
        painter.circle_filled(*last, 5.5, color.gamma_multiply(0.22));
        painter.circle_filled(*last, 2.6, color);
        painter.circle_filled(*last, 1.1, theme::text());
    }
}

/// Preenchimento em gradiente vertical sob a linha, um quad por segmento.
fn area(painter: &egui::Painter, points: &[egui::Pos2], bottom: f32, color: Color32) {
    let top_fill = color.gamma_multiply(0.26);
    let bottom_fill = Color32::TRANSPARENT;
    let mut mesh = egui::Mesh::default();
    for pair in points.windows(2) {
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(pair[0], top_fill);
        mesh.colored_vertex(pair[1], top_fill);
        mesh.colored_vertex(egui::pos2(pair[1].x, bottom), bottom_fill);
        mesh.colored_vertex(egui::pos2(pair[0].x, bottom), bottom_fill);
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    painter.add(mesh);
}

fn sparkline(ui: &mut Ui, data: &VecDeque<f32>, color: Color32, height: f32) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    spark_grid(ui.painter(), rect);
    if data.len() < 2 {
        return;
    }
    let max = data.iter().copied().fold(1.0_f32, f32::max);
    let points = spark_points(rect, data, max);
    draw_spark_series(ui.painter(), &points, rect.bottom(), color, 1.6);

    if let Some(pos) = response.hover_pos()
        && let Some((idx, pt)) = points
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.x - pos.x).abs().total_cmp(&(b.x - pos.x).abs()))
        && let Some(val) = data.get(idx)
    {
        ui.painter()
            .vline(pt.x, rect.y_range(), Stroke::new(1.0, theme::hairline()));
        ui.painter().circle_filled(*pt, 3.6, color);
        ui.painter()
            .circle_stroke(*pt, 5.0, Stroke::new(1.2, theme::text()));
        response.on_hover_text(format!("{val:.1}%"));
    }
}

/// Duas séries na mesma escala, para download e upload dividirem um gráfico.
fn sparkline_pair(ui: &mut Ui, rx: &VecDeque<f32>, tx: &VecDeque<f32>, height: f32) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    spark_grid(ui.painter(), rect);
    let max = rx.iter().chain(tx.iter()).copied().fold(1.0_f32, f32::max);
    let mut rx_pts: Vec<egui::Pos2> = Vec::new();
    for (i, (data, color, width)) in [(tx, theme::dim(), 1.4_f32), (rx, theme::accent(), 1.6_f32)]
        .into_iter()
        .enumerate()
    {
        if data.len() < 2 {
            continue;
        }
        let points = spark_points(rect, data, max);
        draw_spark_series(ui.painter(), &points, rect.bottom(), color, width);
        if i == 1 {
            rx_pts = points;
        }
    }
    if let Some(pos) = response.hover_pos()
        && let Some((idx, pt)) = rx_pts
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.x - pos.x).abs().total_cmp(&(b.x - pos.x).abs()))
    {
        let r = rx.get(idx).copied().unwrap_or(0.0) as u64;
        let t = tx.get(idx).copied().unwrap_or(0.0) as u64;
        ui.painter()
            .vline(pt.x, rect.y_range(), Stroke::new(1.0, theme::hairline()));
        ui.painter().circle_filled(*pt, 3.6, theme::accent());
        response.on_hover_text(format!("↓ {} · ↑ {}", fmt_rate(r), fmt_rate(t)));
    }
}

fn core_bars(ui: &mut Ui, cores: &[CpuInfo], height: f32) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    if cores.is_empty() {
        return;
    }
    let gap = 2.0;
    let width = ((rect.width() - gap * (cores.len() as f32 - 1.0)) / cores.len() as f32).max(1.0);
    if width < 2.0 {
        return;
    }
    let hover_x = response.hover_pos().map(|p| p.x);
    let mut hovered_core: Option<(usize, &CpuInfo)> = None;
    for (i, core) in cores.iter().enumerate() {
        let x = rect.left() + i as f32 * (width + gap);
        let base =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, rect.height()));
        let is_hovered = hover_x.is_some_and(|hx| hx >= x && hx <= x + width);
        if is_hovered {
            hovered_core = Some((i, core));
        }
        ui.painter().rect_filled(
            base,
            1.5,
            if is_hovered {
                theme::hairline()
            } else {
                theme::hover()
            },
        );
        let fill_h = rect.height() * (core.usage / 100.0).clamp(0.0, 1.0);
        if fill_h > 0.5 {
            let fill = egui::Rect::from_min_max(
                egui::pos2(x, rect.bottom() - fill_h),
                egui::pos2(x + width, rect.bottom()),
            );
            let color = if core.usage >= 90.0 {
                theme::danger()
            } else {
                theme::accent()
            };
            let top = if is_hovered {
                color
            } else {
                color.gamma_multiply(0.95)
            };
            let bottom = color.gamma_multiply(0.45);
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(fill.left_top(), top);
            mesh.colored_vertex(fill.right_top(), top);
            mesh.colored_vertex(fill.right_bottom(), bottom);
            mesh.colored_vertex(fill.left_bottom(), bottom);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().with_clip_rect(fill).add(mesh);
        }
    }
    if let Some((idx, core)) = hovered_core {
        response.on_hover_text(format!(
            "Núcleo #{idx}: {:.0}% · {} MHz",
            core.usage, core.frequency
        ));
    }
}

fn temp_color(temp: f32) -> Color32 {
    if temp >= 85.0 {
        theme::danger()
    } else if temp >= 70.0 {
        theme::warn()
    } else {
        theme::dim()
    }
}

fn cpu_temp(temps: &[(String, f32)]) -> Option<f32> {
    for needle in ["tctl", "package id 0", "coretemp", "tdie", "cputin"] {
        if let Some((_, temp)) = temps
            .iter()
            .find(|(label, _)| label.to_lowercase().contains(needle))
        {
            return Some(*temp);
        }
    }
    None
}

fn cpu_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    snap: &Snapshot,
    hist: &VecDeque<f32>,
    show_cores: &mut bool,
) {
    card(ui, width, height, |ui| {
        if snap.seq == 0 {
            head_icon(ui, Some(CardIcon::Cpu), "CPU", None);
            gauge(ui, 92.0, None);
            small(ui, "aguardando amostra…");
            return;
        }
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(13.0, 13.0), Sense::hover());
            draw_card_icon(ui.painter(), rect.center(), CardIcon::Cpu, theme::accent());
            ui.label(
                RichText::new("CPU")
                    .font(theme::ui(11.0))
                    .color(theme::faint()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill(ui, &format!("{} núcleos", snap.cores.len())).clicked() {
                    *show_cores = true;
                }
            });
        });
        ui.add_space(6.0);
        let temp = cpu_temp(&snap.temps);
        let rows = 3 + usize::from(temp.is_some()) + usize::from(snap.cpu_watts.is_some());
        gauge_row(ui, 104.0, Some(snap.cpu), rows, |ui| {
            if let Some(temp) = temp {
                readout(ui, "TEMP", &format!("{temp:.0} °C"), temp_color(temp));
            }
            if let Some(watts) = snap.cpu_watts {
                readout(ui, "POTÊNCIA", &format!("{watts:.0} W"), theme::text());
            }
            readout(ui, "CLOCK", &average_ghz(&snap.cores), theme::text());
            readout(ui, "LOAD", &format!("{:.2}", snap.load.0), theme::text());
            let peak = hist.iter().copied().fold(0.0_f32, f32::max);
            readout(ui, "PICO", &format!("{peak:.0}%"), theme::text());
        });
        ui.add_space(4.0);
        sparkline(ui, hist, theme::accent(), 34.0);
        ui.add_space(6.0);
        core_bars(ui, &snap.cores, 28.0);
    });
}

fn mem_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, hist: &VecDeque<f32>) {
    let used_pct = pct(snap.mem_used, snap.mem_total);
    let swap_pct = pct(snap.swap_used, snap.swap_total);
    card(ui, width, height, |ui| {
        let mem_badge = (snap.seq > 0).then(|| fmt_bytes(snap.mem_total));
        head_icon(ui, Some(CardIcon::Mem), "Memória", mem_badge.as_deref());
        if snap.seq == 0 {
            gauge(ui, 92.0, None);
            small(ui, "aguardando amostra…");
            return;
        }
        gauge_row(ui, 104.0, Some(used_pct), 3, |ui| {
            let free = snap.mem_total.saturating_sub(snap.mem_used);
            readout(ui, "EM USO", &fmt_bytes(snap.mem_used), theme::text());
            readout(ui, "LIVRE", &fmt_bytes(free), theme::text());
            let peak = hist.iter().copied().fold(0.0_f32, f32::max);
            readout(ui, "PICO", &format!("{peak:.0}%"), theme::text());
        });
        ui.spacing_mut().interact_size.y = 16.0;
        let swap = format!(
            "{} / {}",
            fmt_bytes(snap.swap_used),
            fmt_bytes(snap.swap_total)
        );
        readout(ui, "SWAP", &swap, theme::dim());
        bar(ui, swap_pct / 100.0);
        ui.add_space(6.0);
        sparkline(ui, hist, theme::accent(), 34.0);
    });
}

fn gpu_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, selected: &mut usize) {
    card(ui, width, height, |ui| {
        let count = snap.gpus.len();
        if count == 0 {
            head_icon(ui, Some(CardIcon::Gpu), "GPU", None);
            big(ui, "—", theme::faint());
            small(
                ui,
                if snap.seq == 0 {
                    "aguardando amostra…"
                } else {
                    "nenhuma GPU exposta pelo driver"
                },
            );
            return;
        }
        // Duas placas cabem juntas no mesmo card; com mais, segue o seletor.
        if count == 2 {
            head(ui, "GPU", None);
            gpu_compact(ui, &snap.gpus[0]);
            ui.separator();
            gpu_compact(ui, &snap.gpus[1]);
            return;
        }
        let index = (*selected).min(count.saturating_sub(1));
        *selected = index;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(13.0, 13.0), Sense::hover());
            draw_card_icon(ui.painter(), rect.center(), CardIcon::Gpu, theme::accent());
            ui.label(
                RichText::new("GPU")
                    .font(theme::ui(11.0))
                    .color(theme::faint()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if count > 1 {
                    if nav(ui, "›", index + 1 < count).clicked() && index + 1 < count {
                        *selected = index + 1;
                    }
                    ui.label(
                        RichText::new(format!("{} de {}", index + 1, count))
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    );
                    if nav(ui, "‹", index > 0).clicked() && index > 0 {
                        *selected -= 1;
                    }
                }
            });
        });
        ui.add_space(6.0);
        let gpu = &snap.gpus[index];
        let rows = [gpu.temp, gpu.hotspot, gpu.watts].iter().flatten().count();
        gauge_row(ui, 104.0, gpu.usage, rows, |ui| {
            if let Some(temp) = gpu.temp {
                readout(ui, "TEMP", &format!("{temp:.0} °C"), temp_color(temp));
            }
            if let Some(hotspot) = gpu.hotspot {
                readout(
                    ui,
                    "HOTSPOT",
                    &format!("{hotspot:.0} °C"),
                    temp_color(hotspot),
                );
            }
            if let Some(watts) = gpu.watts {
                readout(ui, "POTÊNCIA", &format!("{watts:.0} W"), theme::text());
            }
        });
        ui.add(
            Label::new(
                RichText::new(&gpu.name)
                    .font(theme::mono(11.0))
                    .color(theme::faint()),
            )
            .truncate(),
        );
        ui.add_space(4.0);
        match (gpu.used_memory, gpu.total_memory) {
            (Some(used), Some(total)) => {
                let used_pct = pct(used, total);
                ui.horizontal(|ui| {
                    small(ui, "VRAM");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        small(ui, &format!("{} / {}", fmt_bytes(used), fmt_bytes(total)));
                    });
                });
                ui.add_space(6.0);
                bar(ui, used_pct / 100.0);
                ui.add_space(4.0);
                small(ui, &format!("{used_pct:.0}% da memória de vídeo"));
            }
            _ => small(ui, "VRAM indisponível"),
        }
        if gpu.usage.is_none() {
            ui.add_space(6.0);
            small(ui, "o driver não informa o uso");
        }
    });
}

/// Uma placa em metade do card: uso em tamanho médio, o resto nas fontes de sempre.
fn gpu_compact(ui: &mut Ui, gpu: &super::GpuInfo) {
    gauge_row(ui, 82.0, gpu.usage, 4, |ui| {
        ui.add(Label::new(mono(gpu.name.clone(), theme::dim())).truncate());
        let mut line: Vec<String> = Vec::new();
        line.extend(gpu.temp.map(|temp| format!("{temp:.0} °C")));
        line.extend(gpu.watts.map(|watts| format!("{watts:.0} W")));
        let color = gpu
            .temp
            .map_or(theme::text(), |temp| match temp_color(temp) {
                calm if calm == theme::dim() => theme::text(),
                alert => alert,
            });
        ui.add(Label::new(mono(line.join(" · "), color)).truncate());
        match (gpu.used_memory, gpu.total_memory) {
            (Some(used), Some(total)) => {
                ui.add(
                    Label::new(mono(
                        format!("VRAM {} / {}", fmt_bytes(used), fmt_bytes(total)),
                        theme::faint(),
                    ))
                    .truncate(),
                );
                bar(ui, pct(used, total) / 100.0);
            }
            _ => small(ui, "VRAM indisponível"),
        }
    });
}

fn nav(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    let color = if enabled {
        theme::text()
    } else {
        theme::faint()
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).font(theme::ui(14.0)).color(color))
            .fill(theme::lit(ui, Color32::TRANSPARENT))
            .stroke(Stroke::NONE)
            .min_size(egui::vec2(20.0, 18.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn cores_window(ctx: &egui::Context, snap: &Snapshot, open: &mut bool) {
    egui::Window::new("Núcleos da CPU")
        .id(egui::Id::unique("cpu-cores-window"))
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(460.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(
                RichText::new(format!(
                    "{} núcleos · {} · uso total {:.0}%",
                    snap.cores.len(),
                    average_ghz(&snap.cores),
                    snap.cpu
                ))
                .font(theme::mono(11.5))
                .color(theme::dim()),
            );
            ui.add_space(10.0);
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    egui::Grid::new("cpu-cores-grid")
                        .num_columns(4)
                        .spacing([10.0, 6.0])
                        .min_col_width(0.0)
                        .show(ui, |ui| {
                            for head in ["#", "USO", "", "FREQ"] {
                                ui.label(
                                    RichText::new(head)
                                        .font(theme::mono(10.0))
                                        .color(theme::faint()),
                                );
                            }
                            ui.end_row();
                            for (index, core) in snap.cores.iter().enumerate() {
                                ui.label(
                                    RichText::new(format!("{index:>2}"))
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                );
                                ui.label(
                                    RichText::new(format!("{:>5.1}%", core.usage))
                                        .font(theme::mono(11.0))
                                        .color(value_color(core.usage)),
                                );
                                let (rect, _) =
                                    ui.allocate_exact_size(egui::vec2(180.0, 8.0), Sense::hover());
                                ui.painter().rect_filled(rect, 3.0, theme::hover());
                                let fill = rect.width() * (core.usage / 100.0).clamp(0.0, 1.0);
                                if fill > 0.5 {
                                    let color = if core.usage >= 90.0 {
                                        theme::danger()
                                    } else {
                                        theme::accent()
                                    };
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            rect.min,
                                            egui::vec2(fill, rect.height()),
                                        ),
                                        3.0,
                                        color,
                                    );
                                }
                                let freq = if core.frequency > 0 {
                                    format!("{:.1} GHz", core.frequency as f32 / 1000.0)
                                } else {
                                    "—".to_string()
                                };
                                ui.label(
                                    RichText::new(freq)
                                        .font(theme::mono(11.0))
                                        .color(theme::dim()),
                                );
                                ui.end_row();
                            }
                        });
                });
        });
}

fn net_window(ctx: &egui::Context, snap: &Snapshot, open: &mut bool) {
    egui::Window::new("Interfaces de rede")
        .id(egui::Id::unique("monitor-net-window"))
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(520.0)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            if snap.ifaces.is_empty() {
                small(
                    ui,
                    if snap.seq == 0 {
                        "aguardando amostra…"
                    } else {
                        "`ip addr` indisponível"
                    },
                );
                return;
            }
            egui::Grid::new("net-ifaces")
                .num_columns(3)
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for title in ["INTERFACE", "ESTADO", "ENDEREÇOS"] {
                        ui.label(header(title));
                    }
                    ui.end_row();
                    for iface in &snap.ifaces {
                        let vpn = ["tun", "tap", "wg", "tailscale", "zt"]
                            .iter()
                            .any(|prefix| iface.name.starts_with(prefix));
                        ui.label(
                            RichText::new(if vpn {
                                format!("{} · VPN", iface.name)
                            } else {
                                iface.name.clone()
                            })
                            .font(theme::mono(11.5))
                            .color(if vpn {
                                theme::accent()
                            } else {
                                theme::text()
                            }),
                        );
                        ui.label(RichText::new(&iface.state).font(theme::mono(10.5)).color(
                            if iface.state == "UP" {
                                theme::dim()
                            } else {
                                theme::faint()
                            },
                        ));
                        let addresses = if iface.addresses.is_empty() {
                            "—".to_string()
                        } else {
                            iface.addresses.join("  ")
                        };
                        ui.label(
                            RichText::new(addresses)
                                .font(theme::mono(10.5))
                                .color(theme::dim()),
                        );
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            ui.label(
                RichText::new(format!(
                    "DNS: {}",
                    if snap.dns.is_empty() {
                        "—".to_string()
                    } else {
                        snap.dns.join(", ")
                    }
                ))
                .font(theme::mono(11.0))
                .color(theme::faint()),
            );
        });
}

#[allow(clippy::too_many_arguments)]
fn ports_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    snap: &Snapshot,
    open: &mut bool,
    confirm: Option<u32>,
    force: Option<u32>,
    msg: Option<&str>,
) -> Option<u32> {
    let mut target = None;
    card(ui, width, height, |ui| {
        head_more(
            ui,
            "Portas",
            &msg.map_or_else(
                || format!("top {LIST_ROWS} de {}", snap.ports.len()),
                str::to_string,
            ),
            open,
        );
        if snap.ports.is_empty() {
            small(
                ui,
                if snap.seq == 0 {
                    "aguardando amostra…"
                } else {
                    "nenhuma porta em escuta (ou `ss`/`netstat` indisponível)"
                },
            );
            return;
        }
        // Endereço fica com o espaço livre; processo tem teto e corta com "…".
        let (port_w, proto_w, action_w) = (52.0, 44.0, 58.0);
        let avail = ui.available_width() - port_w - proto_w - action_w - LIST_SPACING[0] * 4.0;
        let process_w = (avail * 0.4).clamp(60.0, 150.0);
        let address_w = (avail - process_w).max(50.0);
        let widths = [port_w, proto_w, address_w, process_w];
        egui::Grid::new("monitor-ports")
            .num_columns(5)
            .striped(true)
            .spacing(LIST_SPACING)
            .min_row_height(LIST_ROW_H)
            .show(ui, |ui| {
                for (i, title) in ["PORTA", "PROTO", "ENDEREÇO", "PROCESSO", ""]
                    .into_iter()
                    .enumerate()
                {
                    if i < widths.len() {
                        cell(ui, widths[i], false, header(title));
                    } else {
                        cell(ui, action_w, false, header(title));
                    }
                }
                ui.end_row();
                for port in snap.ports.iter().take(LIST_ROWS) {
                    let process = if port.process.is_empty() {
                        "—".to_string()
                    } else if port.pid > 0 {
                        format!("{} ({})", port.process, port.pid)
                    } else {
                        port.process.clone()
                    };
                    cell(
                        ui,
                        port_w,
                        false,
                        mono(port.port.to_string(), theme::text()),
                    );
                    cell(ui, proto_w, false, mono(port.proto.clone(), theme::dim()));
                    cell(
                        ui,
                        address_w,
                        false,
                        mono(port.address.clone(), theme::faint()),
                    );
                    cell(ui, process_w, false, mono(process, theme::dim()));
                    ui.allocate_ui_with_layout(
                        egui::vec2(action_w, LIST_ROW_H),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(action_w);
                            if port.pid > 0 && kill_button(ui, port.pid, confirm, force, "Liberar")
                            {
                                target = Some(port.pid);
                            }
                        },
                    );
                    ui.end_row();
                }
            });
    });
    target
}

struct PhysicalDisk {
    name: String,
    mounts: Vec<String>,
    used: u64,
    total: u64,
    read_bps: u64,
    write_bps: u64,
}

/// Extrai o nome do disco físico a partir do caminho do dispositivo Linux
/// (ex.: `/dev/nvme0n1p2` -> `nvme0n1`, `/dev/sda1` -> `sda`).
fn physical_disk_name(device: &str) -> String {
    let base = device.strip_prefix("/dev/").unwrap_or(device);
    if (base.starts_with("nvme") || base.starts_with("mmcblk"))
        && let Some((head, tail)) = base.rsplit_once('p')
        && !head.is_empty()
        && !tail.is_empty()
        && tail.chars().all(|c| c.is_ascii_digit())
    {
        return head.to_string();
    }
    if base.starts_with("sd") || base.starts_with("vd") || base.starts_with("xvd") {
        let trimmed = base.trim_end_matches(|c: char| c.is_ascii_digit());
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    base.to_string()
}

/// Agrupa partições/subvolumes por disco físico sem somar duas vezes o mesmo `device`.
fn physical_disks(disks: &[super::DiskInfo]) -> Vec<PhysicalDisk> {
    let mut seen_devices: Vec<&str> = Vec::new();
    let mut grouped: Vec<PhysicalDisk> = Vec::new();

    for disk in disks {
        let name = physical_disk_name(&disk.device);
        let already_counted = seen_devices.contains(&disk.device.as_str());
        if !already_counted {
            seen_devices.push(disk.device.as_str());
        }

        if let Some(entry) = grouped.iter_mut().find(|d| d.name == name) {
            if !entry.mounts.contains(&disk.mount) {
                entry.mounts.push(disk.mount.clone());
            }
            if !already_counted {
                entry.used = entry.used.saturating_add(disk.used);
                entry.total = entry.total.saturating_add(disk.total);
                entry.read_bps = entry.read_bps.saturating_add(disk.read_bps);
                entry.write_bps = entry.write_bps.saturating_add(disk.write_bps);
            }
        } else {
            grouped.push(PhysicalDisk {
                name,
                mounts: vec![disk.mount.clone()],
                used: disk.used,
                total: disk.total,
                read_bps: disk.read_bps,
                write_bps: disk.write_bps,
            });
        }
    }
    grouped
}

fn disks_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, open: &mut bool) {
    let disks = physical_disks(&snap.disks);
    card(ui, width, height, |ui| {
        let extra = disks.len().saturating_sub(3);
        let badge = (extra > 0).then(|| format!("+{extra}"));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("DISCOS")
                    .font(theme::ui(11.0))
                    .color(theme::faint()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if cfg!(target_os = "linux")
                    && pill(ui, "SMART")
                        .on_hover_text("Saúde dos discos (smartctl, pede senha)")
                        .clicked()
                {
                    *open = true;
                }
                if let Some(badge) = badge {
                    ui.label(
                        RichText::new(badge)
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    );
                }
            });
        });
        if disks.is_empty() {
            small(
                ui,
                if snap.seq == 0 {
                    "aguardando amostra…"
                } else {
                    "nenhum disco encontrado"
                },
            );
            return;
        }
        let shown = disks.iter().take(3);
        let last = disks.len().min(3);
        // `ui.horizontal` usa `interact_size.y` (28 px) como altura mínima;
        // compacta aqui para 3 discos caberem dentro de `ROW_H` sem esticar o card.
        ui.spacing_mut().interact_size.y = 14.0;
        ui.spacing_mut().item_spacing.y = 3.0;
        for (index, disk) in shown.enumerate() {
            let mounts = disk.mounts.join(", ");
            let label = if let Some(first) = disk.mounts.first() {
                format!("{} · {first}", disk.name)
            } else {
                disk.name.clone()
            };
            ui.horizontal(|ui| {
                // O tamanho primeiro: na janela estreita, quem corta é o nome.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    small(
                        ui,
                        &format!("{} / {}", fmt_bytes(disk.used), fmt_bytes(disk.total)),
                    );
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(label)
                                    .font(theme::ui(12.5))
                                    .color(theme::text()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("/dev/{}\nMontagens: {mounts}", disk.name));
                    });
                });
            });
            bar(ui, pct(disk.used, disk.total) / 100.0);
            ui.horizontal(|ui| {
                small(
                    ui,
                    &format!(
                        "R {} · W {}",
                        fmt_rate(disk.read_bps),
                        fmt_rate(disk.write_bps)
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    small(ui, &format!("{:.0}%", pct(disk.used, disk.total)));
                });
            });
            if index + 1 < last {
                ui.add_space(6.0);
            }
        }
    });
}

fn net_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    snap: &Snapshot,
    rx: &VecDeque<f32>,
    tx: &VecDeque<f32>,
    open: &mut bool,
) {
    card(ui, width, height, |ui| {
        let active = snap
            .ifaces
            .iter()
            .find(|iface| iface.state == "UP" && iface.name != "lo")
            .or_else(|| snap.ifaces.iter().find(|iface| iface.name != "lo"));
        head_more(
            ui,
            "Rede",
            active.map_or("sem interface", |iface| iface.name.as_str()),
            open,
        );
        if snap.seq == 0 {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    small(ui, "↓ download");
                    mid(ui, "—", theme::faint());
                });
                ui.add_space(18.0);
                ui.vertical(|ui| {
                    small(ui, "↑ upload");
                    mid(ui, "—", theme::faint());
                });
            });
            ui.add_space(10.0);
            sparkline_pair(ui, rx, tx, 86.0);
            return;
        }
        ui.horizontal(|ui| {
            rate(ui, "↓ download", snap.rx_bps, theme::accent());
            ui.add_space(18.0);
            rate(ui, "↑ upload", snap.tx_bps, theme::dim());
        });
        ui.add_space(10.0);
        sparkline_pair(ui, rx, tx, 86.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.horizontal(|ui| {
                small(ui, &format!("total ↓ {}", fmt_bytes(snap.rx_total)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    small(ui, &format!("↑ {}", fmt_bytes(snap.tx_total)));
                });
            });
            ui.add_space(4.0);
            ui.separator();
        });
    });
}

fn rate(ui: &mut Ui, label: &str, value: u64, color: Color32) {
    ui.vertical(|ui| {
        small(ui, label);
        mid(ui, &fmt_rate(value), color);
    });
}

fn procs_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, open: &mut bool) {
    card(ui, width, height, |ui| {
        head_more(ui, "Processos", &format!("top {LIST_ROWS} por CPU"), open);
        if snap.procs.is_empty() {
            small(
                ui,
                if snap.seq == 0 {
                    "aguardando amostra…"
                } else {
                    "sem processos ativos no instante da amostra"
                },
            );
            return;
        }
        // Larguras fixas nos números; o nome fica com o resto do card.
        let (pid_w, cpu_w, mem_w) = (56.0, 52.0, 72.0);
        let name_w =
            (ui.available_width() - pid_w - cpu_w - mem_w - LIST_SPACING[0] * 3.0).max(60.0);
        let widths = [pid_w, name_w, cpu_w, mem_w];
        egui::Grid::new("monitor-procs")
            .num_columns(4)
            .striped(true)
            .spacing(LIST_SPACING)
            .min_row_height(LIST_ROW_H)
            .show(ui, |ui| {
                for (i, title) in ["PID", "NOME", "CPU", "MEM"].into_iter().enumerate() {
                    cell(ui, widths[i], i >= 2, header(title));
                }
                ui.end_row();

                for process in snap.procs.iter().take(LIST_ROWS) {
                    cell(
                        ui,
                        pid_w,
                        false,
                        mono(process.pid.to_string(), theme::faint()),
                    );
                    cell(ui, name_w, false, mono(process.name.clone(), theme::text()));
                    cell(
                        ui,
                        cpu_w,
                        true,
                        mono(format!("{:.1}%", process.cpu), theme::dim()),
                    );
                    cell(
                        ui,
                        mem_w,
                        true,
                        mono(fmt_bytes(process.memory), theme::dim()),
                    );
                    ui.end_row();
                }
            });
    });
}

/// Célula de largura fixa numa tabela; texto que não cabe termina em "…".
fn cell(ui: &mut Ui, width: f32, align_right: bool, text: RichText) {
    let layout = if align_right {
        Layout::right_to_left(Align::Center)
    } else {
        Layout::left_to_right(Align::Center)
    };
    ui.allocate_ui_with_layout(egui::vec2(width, LIST_ROW_H), layout, |ui| {
        ui.set_width(width);
        ui.add(Label::new(text).truncate());
    });
}

fn header(title: &str) -> RichText {
    RichText::new(title)
        .font(theme::mono(10.0))
        .color(theme::faint())
}

fn mono(text: String, color: Color32) -> RichText {
    RichText::new(text).font(theme::mono(11.0)).color(color)
}

fn right(ui: &mut Ui, text: &str) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.label(
            RichText::new(text)
                .font(theme::mono(11.0))
                .color(theme::dim()),
        );
    });
}

fn temps_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot) {
    card(ui, width, height, |ui| {
        let sensors = (snap.seq > 0).then(|| format!("{} sensores", snap.temps.len()));
        head(ui, "Temperaturas", sensors.as_deref());
        // Mantém as 5 linhas compactas para o rodapé `bottom_up` não sobrepor nem esticar o card.
        ui.spacing_mut().interact_size.y = 16.0;
        ui.spacing_mut().item_spacing.y = 3.0;
        if snap.temps.is_empty() {
            small(
                ui,
                if snap.seq == 0 {
                    "aguardando amostra…"
                } else {
                    "sem sensores expostos"
                },
            );
        } else {
            for (label, temperature) in snap.temps.iter().take(5) {
                ui.horizontal(|ui| {
                    ui.add(
                        Label::new(
                            RichText::new(elide(label, 16))
                                .font(theme::ui(12.0))
                                .color(theme::dim()),
                        )
                        .truncate(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{temperature:.0} °C"))
                                .font(theme::mono(11.0))
                                .color(temp_color(*temperature)),
                        );
                    });
                });
            }
        }
        // Rodapé preso ao fundo do cartão; bottom_up desenha de baixo para cima.
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "load {:.2} {:.2} {:.2} · {} núcleos · {}",
                        snap.load.0,
                        snap.load.1,
                        snap.load.2,
                        snap.cores.len(),
                        average_ghz(&snap.cores)
                    ))
                    .font(theme::mono(11.0))
                    .color(theme::faint()),
                )
                .truncate(),
            );
            small(ui, &format!("uptime {}", fmt_uptime(snap.uptime)));
            ui.add_space(2.0);
            ui.separator();
        });
    });
}

fn average_ghz(cores: &[CpuInfo]) -> String {
    let freqs: Vec<u64> = cores
        .iter()
        .map(|core| core.frequency)
        .filter(|freq| *freq > 0)
        .collect();
    if freqs.is_empty() {
        return "—".to_string();
    }
    let avg = freqs.iter().sum::<u64>() as f32 / freqs.len() as f32;
    format!("{:.1} GHz", avg / 1000.0)
}

fn fmt_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Duas placas no card de GPU cabem na altura e na largura do card, sem cortar.
    #[test]
    fn two_gpus_fit_the_card() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let gpu = super::super::GpuInfo {
            name: "AMD Radeon RX 9060 XT (RADV GFX1200)".to_string(),
            usage: Some(56.0),
            used_memory: Some(13 << 30),
            total_memory: Some(16 << 30),
            temp: Some(61.0),
            hotspot: Some(78.0),
            watts: Some(140.0),
        };
        // 170 pt: largura útil do card na janela mínima (900 pt).
        let (mut height, mut width) = (0.0, 0.0);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = ui
                .vertical(|ui| {
                    ui.set_width(170.0);
                    head(ui, "GPU", None);
                    gpu_compact(ui, &gpu);
                    ui.separator();
                    gpu_compact(ui, &gpu);
                })
                .response
                .rect;
            height = rect.height();
            width = rect.width();
        });
        output.textures_delta.clear();
        // Área útil do card: ROW_H menos a moldura que `card` desconta.
        assert!(height <= ROW_H - 34.0, "conteúdo com {height} pt não cabe");
        assert!(width <= 170.0, "linha com {width} pt estoura a largura");
    }

    /// Nome e endereço longos cortam com "…" em vez de alargar a tabela.
    #[test]
    fn long_names_stay_inside_the_list_cards() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let long = "um-processo-com-nome-bem-comprido-demais".repeat(2);
        let snap = Snapshot {
            seq: 1,
            procs: vec![
                super::super::ProcInfo {
                    pid: 1_234_567,
                    name: long.clone(),
                    cpu: 99.9,
                    memory: 12 << 30,
                    ..Default::default()
                };
                LIST_ROWS
            ],
            ports: vec![
                super::super::PortInfo {
                    proto: "tcp6".to_string(),
                    port: 65_535,
                    address: "[fe80::1234:5678:9abc:def0]".to_string(),
                    process: long,
                    pid: 1_234_567,
                };
                LIST_ROWS
            ],
            ..Default::default()
        };
        type Card = fn(&mut Ui, f32, f32, &Snapshot, &mut bool);
        let cards: [Card; 2] = [procs_card, |ui, width, height, snap, open| {
            ports_card(ui, width, height, snap, open, None, None, None);
        }];
        for card_fn in cards {
            let mut width = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                width = ui
                    .vertical(|ui| card_fn(ui, 360.0, ROW_H, &snap, &mut false))
                    .response
                    .rect
                    .width();
            });
            output.textures_delta.clear();
            // Base: o mesmo card sem nada dentro (a moldura soma a borda).
            let mut base = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                base = ui
                    .vertical(|ui| card_fn(ui, 360.0, ROW_H, &Snapshot::default(), &mut false))
                    .response
                    .rect
                    .width();
            });
            output.textures_delta.clear();
            assert!(
                width <= base,
                "tabela com {width} pt passa do card ({base} pt)"
            );
        }
    }

    /// Saída de um disco reprovado, que o smartctl devolve com código 8.
    #[test]
    fn failing_disk_keeps_its_verdict() {
        let raw = "=== START OF READ SMART DATA SECTION ===\n\
                   SMART overall-health self-assessment test result: FAILED!\n\
                   Drive failure expected in less than 24 hours. SAVE ALL DATA.\n";
        assert!(smart_verdict(raw).unwrap().ends_with("FAILED!"));
        assert!(smart_verdict("Smartctl open device: /dev/sdz failed").is_none());
    }

    #[test]
    fn armed_kill_does_not_outlive_the_process() {
        let mut monitor = Monitor::new(egui::Context::default());
        monitor.force_kill = Some(42);
        let mut snap = Snapshot {
            ports: vec![super::super::PortInfo {
                pid: 42,
                ..Default::default()
            }],
            ..Default::default()
        };
        monitor.forget_dead_target(&snap);
        assert_eq!(monitor.force_kill, Some(42));
        snap.ports.clear();
        monitor.forget_dead_target(&snap);
        assert_eq!(monitor.force_kill, None);
    }

    #[test]
    fn segments_light_up_with_the_load() {
        assert_eq!(lit_segments(0.0, 36), 0);
        assert_eq!(lit_segments(0.001, 36), 1);
        assert_eq!(lit_segments(0.5, 36), 18);
        assert_eq!(lit_segments(7.0, 36), 36);
    }

    #[test]
    fn formats_uptime() {
        assert_eq!(fmt_uptime(90), "1m");
        assert_eq!(fmt_uptime(3_600 + 120), "1h 2m");
        assert_eq!(fmt_uptime(2 * 86_400 + 3_600), "2d 1h");
    }

    #[test]
    fn averages_only_known_frequencies() {
        let cores = vec![
            CpuInfo {
                usage: 0.0,
                frequency: 3000,
            },
            CpuInfo {
                usage: 0.0,
                frequency: 0,
            },
        ];
        assert_eq!(average_ghz(&cores), "3.0 GHz");
        assert_eq!(average_ghz(&[]), "—");
    }
}
