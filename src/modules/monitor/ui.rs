//! Cartões do Monitor em uma grade de três linhas: métricas no topo, I/O no
//! meio e detalhe embaixo.

use std::collections::VecDeque;

use eframe::egui;
use egui::{Align, Color32, Frame, Label, Layout, Margin, RichText, Sense, Stroke, Ui};

use super::{CpuInfo, HISTORY, Monitor, Snapshot, pct};
use crate::format::{elide, fmt_bytes, fmt_rate};
use crate::theme;

const GAP: f32 = 16.0;
const ROW_H: f32 = 268.0;

impl Monitor {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let Some(snap) = self.latest() else {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(
                    RichText::new("Coletando a primeira amostra…")
                        .font(theme::ui(13.0))
                        .color(theme::faint()),
                );
            });
            return;
        };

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
                            net_card(ui, col, ROW_H, &snap, &self.rx_hist, &self.tx_hist);
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            disks_card(ui, col, ROW_H, &snap);
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            temps_card(ui, last, ROW_H, &snap);
                        });

                        ui.add_space(GAP - ui.spacing().item_spacing.y);
                        let half = ((total - GAP) / 2.0).floor();
                        ui.horizontal_top(|ui| {
                            procs_card(ui, half, ROW_H, &snap, &mut self.show_procs);
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            ports_card(ui, total - GAP - half, ROW_H, &snap, &mut self.show_ports);
                        });

                        if self.show_procs || self.show_ports {
                            self.detail_windows(ui.ctx(), &snap);
                        }

                        if self.show_cores {
                            cores_window(ui.ctx(), &snap, &mut self.show_cores);
                        }
                    });
            });
    }
}

fn card(ui: &mut Ui, width: f32, height: f32, body: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        Layout::top_down(Align::Min),
        |ui| {
            Frame::new()
                .fill(theme::raised())
                .stroke(Stroke::new(1.0, theme::hairline()))
                .corner_radius(16)
                .inner_margin(Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(if theme::is_light() { 14 } else { 60 }),
                })
                .show(ui, |ui| {
                    ui.set_width((width - 32.0).max(40.0));
                    ui.set_height((height - 34.0).max(20.0));
                    body(ui);
                });
        },
    );
}

/// Título do cartão com um valor curto alinhado à direita.
fn head(ui: &mut Ui, title: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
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
            ui.label(
                RichText::new(right)
                    .font(theme::mono(10.5))
                    .color(theme::faint()),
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
            .fill(bg)
            .stroke(Stroke::NONE)
            .corner_radius(7)
            .small(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl Monitor {
    fn detail_windows(&mut self, ctx: &egui::Context, snap: &Snapshot) {
        let mut target = None;
        if self.show_procs {
            let confirm = self.confirm_kill;
            let msg = self.kill_msg.clone();
            detail_window(
                ctx,
                "Processos",
                &mut self.show_procs,
                msg.as_deref(),
                |ui| {
                    egui::Grid::new("procs-detail")
                        .num_columns(5)
                        .striped(true)
                        .spacing([14.0, 6.0])
                        .show(ui, |ui| {
                            for title in ["PID", "NOME", "CPU", "MEM", ""] {
                                ui.label(
                                    RichText::new(title)
                                        .font(theme::mono(10.0))
                                        .color(theme::faint()),
                                );
                            }
                            ui.end_row();
                            for process in &snap.procs {
                                ui.label(
                                    RichText::new(process.pid.to_string())
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                );
                                ui.add(
                                    Label::new(RichText::new(&process.name).font(theme::ui(12.0)))
                                        .truncate(),
                                );
                                right(ui, &format!("{:.1}%", process.cpu));
                                right(ui, &fmt_bytes(process.memory));
                                if kill_button(ui, process.pid, confirm, "Encerrar") {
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
                                } else if kill_button(ui, port.pid, confirm, "Liberar") {
                                    target = Some(port.pid);
                                }
                                ui.end_row();
                            }
                        });
                },
            );
        }
        if let Some(pid) = target {
            if self.confirm_kill == Some(pid) {
                self.confirm_kill = None;
                self.kill_msg = Some(
                    match crate::proc::run("kill", &["-TERM", &pid.to_string()]) {
                        Ok(_) => format!("SIGTERM enviado ao PID {pid}"),
                        Err(err) => format!("Falha ao encerrar {pid}: {err}"),
                    },
                );
            } else {
                self.confirm_kill = Some(pid);
            }
        }
        if !self.show_procs && !self.show_ports {
            self.confirm_kill = None;
            self.kill_msg = None;
        }
    }
}

fn detail_window(
    ctx: &egui::Context,
    title: &str,
    open: &mut bool,
    msg: Option<&str>,
    body: impl FnOnce(&mut Ui),
) {
    egui::Window::new(title)
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(620.0)
        .default_height(460.0)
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
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, body);
        });
}

/// Primeiro clique arma, segundo confirma: devolve true em ambos.
fn kill_button(ui: &mut Ui, pid: u32, confirm: Option<u32>, label: &str) -> bool {
    if confirm == Some(pid) {
        pill_colored(ui, "Confirmar?", Color32::WHITE, theme::danger()).clicked()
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

fn bar(ui: &mut Ui, fraction: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 4.0, theme::hover());
    let fraction = fraction.clamp(0.0, 1.0);
    let filled = rect.width() * fraction;
    if filled > 0.5 {
        let color = if fraction >= 0.9 {
            theme::danger()
        } else {
            theme::accent()
        };
        let fill = egui::Rect::from_min_size(rect.min, egui::vec2(filled, rect.height()));
        ui.painter().rect_filled(fill, 3.0, color);
    }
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

/// Preenchimento translúcido sob a linha, um quad por segmento.
fn area(ui: &Ui, points: &[egui::Pos2], bottom: f32, color: Color32) {
    let fill = color.gamma_multiply(0.16);
    let mut mesh = egui::Mesh::default();
    for pair in points.windows(2) {
        let i = mesh.vertices.len() as u32;
        for p in [
            pair[0],
            pair[1],
            egui::pos2(pair[1].x, bottom),
            egui::pos2(pair[0].x, bottom),
        ] {
            mesh.colored_vertex(p, fill);
        }
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    ui.painter().add(mesh);
}

fn sparkline(ui: &mut Ui, data: &VecDeque<f32>, color: Color32, height: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, theme::hairline()),
    );
    if data.len() < 2 {
        return;
    }
    let max = data.iter().copied().fold(1.0_f32, f32::max);
    let points = spark_points(rect, data, max);
    area(ui, &points, rect.bottom(), color);
    if let Some(last) = points.last() {
        ui.painter().circle_filled(*last, 2.6, color);
    }
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(1.6, color)));
}

/// Duas séries na mesma escala, para download e upload dividirem um gráfico.
fn sparkline_pair(ui: &mut Ui, rx: &VecDeque<f32>, tx: &VecDeque<f32>, height: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, theme::hairline()),
    );
    let max = rx.iter().chain(tx.iter()).copied().fold(1.0_f32, f32::max);
    for (data, color) in [(tx, theme::dim()), (rx, theme::accent())] {
        if data.len() < 2 {
            continue;
        }
        let points = spark_points(rect, data, max);
        area(ui, &points, rect.bottom(), color);
        if let Some(last) = points.last() {
            ui.painter().circle_filled(*last, 2.4, color);
        }
        ui.painter()
            .add(egui::Shape::line(points, Stroke::new(1.4, color)));
    }
}

fn core_bars(ui: &mut Ui, cores: &[CpuInfo], height: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    if cores.is_empty() {
        return;
    }
    let gap = 2.0;
    let width = ((rect.width() - gap * (cores.len() as f32 - 1.0)) / cores.len() as f32).max(1.0);
    if width < 2.0 {
        return;
    }
    for (i, core) in cores.iter().enumerate() {
        let x = rect.left() + i as f32 * (width + gap);
        let base =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, rect.height()));
        ui.painter().rect_filled(base, 1.5, theme::hover());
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
            ui.painter().rect_filled(fill, 1.5, color);
        }
    }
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
        head(ui, "CPU", Some(&format!("{} núcleos", snap.cores.len())));
        ui.horizontal(|ui| {
            big(ui, &format!("{:.0}%", snap.cpu), value_color(snap.cpu));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                small(
                    ui,
                    &format!("{} · load {:.2}", average_ghz(&snap.cores), snap.load.0),
                );
            });
        });
        ui.add_space(6.0);
        sparkline(ui, hist, theme::accent(), 34.0);
        ui.add_space(8.0);
        core_bars(ui, &snap.cores, 30.0);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Ver núcleos")
                            .font(theme::ui(11.5))
                            .color(theme::accent()),
                    )
                    .fill(theme::accent_soft())
                    .stroke(Stroke::NONE)
                    .corner_radius(7)
                    .small(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *show_cores = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let peak = hist.iter().copied().fold(0.0_f32, f32::max);
                small(ui, &format!("pico {}%", peak.round() as u32));
            });
        });
    });
}

fn mem_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, hist: &VecDeque<f32>) {
    let used_pct = pct(snap.mem_used, snap.mem_total);
    let swap_pct = pct(snap.swap_used, snap.swap_total);
    card(ui, width, height, |ui| {
        head(
            ui,
            "Memória",
            Some(&format!(
                "{} / {}",
                fmt_bytes(snap.mem_used),
                fmt_bytes(snap.mem_total)
            )),
        );
        big(ui, &format!("{used_pct:.0}%"), value_color(used_pct));
        small(ui, "em uso");
        ui.add_space(8.0);
        bar(ui, used_pct / 100.0);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            small(ui, "swap");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                small(
                    ui,
                    &format!(
                        "{} / {}",
                        fmt_bytes(snap.swap_used),
                        fmt_bytes(snap.swap_total)
                    ),
                );
            });
        });
        ui.add_space(6.0);
        bar(ui, swap_pct / 100.0);
        ui.add_space(10.0);
        sparkline(ui, hist, theme::accent(), 28.0);
    });
}

fn gpu_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, selected: &mut usize) {
    card(ui, width, height, |ui| {
        let count = snap.gpus.len();
        if count == 0 {
            head(ui, "GPU", None);
            big(ui, "—", theme::faint());
            small(ui, "nenhuma GPU exposta pelo driver");
            return;
        }
        let index = (*selected).min(count.saturating_sub(1));
        *selected = index;
        ui.horizontal(|ui| {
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
        match gpu.usage {
            Some(usage) => {
                big(ui, &format!("{usage:.0}%"), value_color(usage));
                ui.add_space(4.0);
                bar(ui, usage / 100.0);
            }
            None => big(ui, "N/A", theme::faint()),
        }
        ui.add(
            Label::new(
                RichText::new(&gpu.name)
                    .font(theme::mono(11.0))
                    .color(theme::faint()),
            )
            .truncate(),
        );
        ui.add_space(8.0);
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

fn nav(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    let color = if enabled {
        theme::text()
    } else {
        theme::faint()
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).font(theme::ui(14.0)).color(color))
            .fill(Color32::TRANSPARENT)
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

fn ports_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, open: &mut bool) {
    card(ui, width, height, |ui| {
        head_more(
            ui,
            "Portas",
            &format!("{} em escuta", snap.ports.len()),
            open,
        );
        if snap.ports.is_empty() {
            small(ui, "nenhuma porta em escuta (ou `ss` indisponível)");
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(190.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("monitor-ports")
                    .num_columns(4)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for title in ["PORTA", "PROTO", "ENDEREÇO", "PROCESSO"] {
                            ui.label(
                                RichText::new(title)
                                    .font(theme::mono(10.0))
                                    .color(theme::faint()),
                            );
                        }
                        ui.end_row();
                        for port in &snap.ports {
                            ui.label(
                                RichText::new(port.port.to_string())
                                    .font(theme::mono(11.0))
                                    .color(theme::text()),
                            );
                            ui.label(
                                RichText::new(&port.proto)
                                    .font(theme::mono(10.5))
                                    .color(theme::dim()),
                            );
                            ui.add(
                                Label::new(
                                    RichText::new(&port.address)
                                        .font(theme::mono(10.5))
                                        .color(theme::faint()),
                                )
                                .truncate(),
                            );
                            let process = if port.process.is_empty() {
                                "—".to_string()
                            } else if port.pid > 0 {
                                format!("{} ({})", port.process, port.pid)
                            } else {
                                port.process.clone()
                            };
                            ui.label(
                                RichText::new(process)
                                    .font(theme::mono(11.0))
                                    .color(theme::dim()),
                            );
                            ui.end_row();
                        }
                    });
            });
    });
}

fn disks_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot) {
    card(ui, width, height, |ui| {
        let extra = snap.disks.len().saturating_sub(3);
        let badge = (extra > 0).then(|| format!("+{extra}"));
        head(ui, "Discos", badge.as_deref());
        if snap.disks.is_empty() {
            small(ui, "nenhum disco encontrado");
            return;
        }
        let shown = snap.disks.iter().take(3);
        let last = snap.disks.len().min(3);
        for (index, disk) in shown.enumerate() {
            ui.horizontal(|ui| {
                ui.add(
                    Label::new(
                        RichText::new(&disk.mount)
                            .font(theme::ui(12.5))
                            .color(theme::text()),
                    )
                    .truncate(),
                )
                .on_hover_text(&disk.device);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    small(
                        ui,
                        &format!("{} / {}", fmt_bytes(disk.used), fmt_bytes(disk.total)),
                    );
                });
            });
            ui.add_space(3.0);
            bar(ui, pct(disk.used, disk.total) / 100.0);
            ui.add_space(3.0);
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
                ui.add_space(16.0);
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
) {
    card(ui, width, height, |ui| {
        head(ui, "Rede", None);
        ui.horizontal(|ui| {
            rate(ui, "↓ download", snap.rx_bps, theme::accent());
            ui.add_space(18.0);
            rate(ui, "↑ upload", snap.tx_bps, theme::dim());
        });
        ui.add_space(8.0);
        sparkline_pair(ui, rx, tx, 58.0);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            small(ui, &format!("total ↓ {}", fmt_bytes(snap.rx_total)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                small(ui, &format!("↑ {}", fmt_bytes(snap.tx_total)));
            });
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
        head_more(ui, "Processos", "top 8 por CPU", open);
        if snap.procs.is_empty() {
            small(ui, "sem processos ativos no instante da amostra");
            return;
        }
        egui::Grid::new("monitor-procs")
            .num_columns(4)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                for title in ["PID", "NOME", "CPU", "MEM"] {
                    ui.label(
                        RichText::new(title)
                            .font(theme::mono(10.0))
                            .color(theme::faint()),
                    );
                }
                ui.end_row();

                for process in snap.procs.iter().take(8) {
                    ui.label(
                        RichText::new(process.pid.to_string())
                            .font(theme::mono(11.5))
                            .color(theme::faint()),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(elide(&process.name, 30))
                                .font(theme::ui(12.0))
                                .color(theme::text()),
                        )
                        .truncate(),
                    );
                    right(ui, &format!("{:.1}%", process.cpu));
                    right(ui, &fmt_bytes(process.memory));
                    ui.end_row();
                }
            });
    });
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
        head(
            ui,
            "Temperaturas",
            Some(&format!("{} sensores", snap.temps.len())),
        );
        if snap.temps.is_empty() {
            small(ui, "sem sensores expostos");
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
                        let color = if *temperature >= 85.0 {
                            theme::danger()
                        } else if *temperature >= 70.0 {
                            theme::accent()
                        } else {
                            theme::dim()
                        };
                        ui.label(
                            RichText::new(format!("{temperature:.0} °C"))
                                .font(theme::mono(11.0))
                                .color(color),
                        );
                    });
                });
                ui.add_space(8.0);
            }
        }
        // Rodapé preso ao fundo do cartão; bottom_up desenha de baixo para cima.
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            small(
                ui,
                &format!(
                    "load {:.2} {:.2} {:.2} · {} núcleos · {}",
                    snap.load.0,
                    snap.load.1,
                    snap.load.2,
                    snap.cores.len(),
                    average_ghz(&snap.cores)
                ),
            );
            ui.add_space(2.0);
            small(ui, &format!("uptime {}", fmt_uptime(snap.uptime)));
            ui.add_space(4.0);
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
