//! Cartões do Monitor em uma grade de três linhas: métricas no topo, I/O no
//! meio e detalhe embaixo.

use std::collections::VecDeque;

use eframe::egui;
use egui::{Align, Color32, Frame, Label, Layout, Margin, RichText, Sense, Stroke, Ui};

use super::{CpuInfo, HISTORY, Monitor, Snapshot, pct};
use crate::format::{elide, fmt_bytes, fmt_rate};
use crate::theme;

const GAP: f32 = 14.0;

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

                        let total = ui.available_width();
                        let cpu_w = ((total - GAP) * 2.0 / 3.0).floor();
                        ui.horizontal(|ui| {
                            cpu_card(ui, cpu_w, 190.0, &snap, &self.cpu_hist);
                            ui.add_space(GAP);
                            mem_card(ui, total - GAP - cpu_w, 190.0, &snap, &self.mem_hist);
                        });

                        ui.add_space(GAP);
                        let third = ((total - GAP * 2.0) / 3.0).floor();
                        ui.horizontal(|ui| {
                            gpu_card(ui, third, 200.0, &snap);
                            ui.add_space(GAP);
                            net_card(ui, third, 200.0, &snap, &self.rx_hist, &self.tx_hist);
                            ui.add_space(GAP);
                            disks_card(ui, total - GAP * 2.0 - third * 2.0, 200.0, &snap);
                        });

                        ui.add_space(GAP);
                        let procs_w = ((total - GAP) * 2.0 / 3.0).floor();
                        ui.horizontal(|ui| {
                            procs_card(ui, procs_w, 268.0, &snap);
                            ui.add_space(GAP);
                            temps_card(ui, total - GAP - procs_w, 268.0, &snap);
                        });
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
                .corner_radius(14)
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width((width - 32.0).max(40.0));
                    ui.set_min_height((height - 32.0).max(20.0));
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
    ui.painter().rect_filled(rect, 3.0, theme::hover());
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
    if let Some(last) = points.last() {
        ui.painter().circle_filled(*last, 2.4, color);
    }
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(1.4, color)));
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

fn cpu_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot, hist: &VecDeque<f32>) {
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
            small(ui, "por núcleo");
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

fn gpu_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot) {
    card(ui, width, height, |ui| {
        let count = snap.gpus.len();
        let badge = (count > 1).then(|| format!("1 de {count}"));
        head(ui, "GPU", badge.as_deref());
        let Some(gpu) = snap.gpus.first() else {
            big(ui, "—", theme::faint());
            small(ui, "nenhuma GPU exposta pelo driver");
            return;
        };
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
                ui.add_space(8.0);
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

fn procs_card(ui: &mut Ui, width: f32, height: f32, snap: &Snapshot) {
    card(ui, width, height, |ui| {
        head(ui, "Processos", Some("top 8 por CPU"));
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

                for process in &snap.procs {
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
            for (label, temperature) in snap.temps.iter().take(7) {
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
                ui.add_space(6.0);
            }
        }
        ui.add_space(4.0);
        ui.separator();
        ui.add_space(6.0);
        small(ui, &format!("uptime {}", fmt_uptime(snap.uptime)));
        ui.add_space(3.0);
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
