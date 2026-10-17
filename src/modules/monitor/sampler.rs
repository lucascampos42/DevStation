//! Thread de amostragem: dona dos tipos do `sysinfo` e publica `Snapshot`s.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use sysinfo::{Components, Disks, Gpus, Networks, ProcessesToUpdate, System};

use super::{CpuInfo, DiskInfo, GpuInfo, ProcInfo, Snapshot};

const INTERVAL: Duration = Duration::from_secs(1);

pub(crate) fn spawn(slot: Arc<Mutex<Option<Snapshot>>>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let mut sys = match System::new_all() {
            Ok(sys) => sys,
            Err(err) => {
                publish(
                    &slot,
                    Snapshot {
                        error: Some(format!("Falha ao ler o sistema: {err}")),
                        ..Snapshot::default()
                    },
                );
                return;
            }
        };
        // A primeira leitura de uso precisa de duas amostras espaçadas.
        sys.refresh_cpu_all();
        std::thread::sleep(Duration::from_millis(300));

        // `Gpus` não é `Send`: nasce e morre dentro desta thread.
        let mut nets = Networks::new_with_refreshed_list().ok();
        let mut disks = Disks::new_with_refreshed_list().ok();
        let mut comps = Components::new_with_refreshed_list().ok();
        let mut gpus = Gpus::new_with_refreshed_list().ok();
        let mut seq = 0u64;

        loop {
            sys.refresh_cpu_all();
            sys.refresh_memory();
            sys.refresh_processes(ProcessesToUpdate::All, true);
            if let Some(nets) = nets.as_mut() {
                nets.refresh(true);
            }
            if let Some(disks) = disks.as_mut() {
                disks.refresh(true);
            }
            if let Some(comps) = comps.as_mut() {
                comps.refresh(true);
            }
            if let Some(gpus) = gpus.as_mut() {
                gpus.refresh(true);
            }

            seq += 1;
            publish(
                &slot,
                collect(
                    seq,
                    &sys,
                    nets.as_ref(),
                    disks.as_ref(),
                    comps.as_ref(),
                    gpus.as_ref(),
                ),
            );
            ctx.request_repaint();
            std::thread::sleep(INTERVAL);
        }
    });
}

fn publish(slot: &Arc<Mutex<Option<Snapshot>>>, snapshot: Snapshot) {
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(snapshot);
    }
}

fn collect(
    seq: u64,
    sys: &System,
    nets: Option<&Networks>,
    disks: Option<&Disks>,
    comps: Option<&Components>,
    gpus: Option<&Gpus>,
) -> Snapshot {
    let cores: Vec<CpuInfo> = sys
        .cpus()
        .iter()
        .map(|cpu| CpuInfo {
            usage: cpu.usage(),
            frequency: cpu.frequency(),
        })
        .collect();

    let (rx_bps, tx_bps, rx_total, tx_total) = nets.map_or((0, 0, 0, 0), |nets| {
        let mut rx = 0u64;
        let mut tx = 0u64;
        let mut rx_total = 0u64;
        let mut tx_total = 0u64;
        for (name, data) in nets {
            // `lo` só carrega tráfego local; contar inflaria o gráfico.
            if name.to_string_lossy() == "lo" {
                continue;
            }
            rx += data.received();
            tx += data.transmitted();
            rx_total += data.total_received();
            tx_total += data.total_transmitted();
        }
        (rx, tx, rx_total, tx_total)
    });

    let disks: Vec<DiskInfo> = disks.map_or_else(Vec::new, |disks| {
        disks
            .iter()
            .filter(|disk| disk.total_space() > 0)
            .map(|disk| {
                let usage = disk.usage();
                let total = disk.total_space();
                DiskInfo {
                    device: disk.name().to_string_lossy().into_owned(),
                    mount: disk.mount_point().display().to_string(),
                    used: total.saturating_sub(disk.available_space()),
                    total,
                    // Uma amostra por segundo: bytes desde o último refresh = B/s.
                    read_bps: usage.read_bytes,
                    write_bps: usage.written_bytes,
                }
            })
            .collect()
    });

    let gpus: Vec<GpuInfo> = gpus.map_or_else(Vec::new, |gpus| {
        gpus.iter()
            .map(|gpu| {
                let mut name = gpu.vendor().unwrap_or_default().to_string();
                if let Some(model) = gpu.model() {
                    if !name.is_empty() {
                        name.push(' ');
                    }
                    name.push_str(model);
                }
                if name.is_empty() {
                    name = "GPU".to_string();
                }
                GpuInfo {
                    name,
                    usage: gpu.usage(),
                    used_memory: gpu.used_memory(),
                    total_memory: gpu.total_memory(),
                }
            })
            .collect()
    });

    let temps: Vec<(String, f32)> = comps.map_or_else(Vec::new, |comps| {
        comps
            .iter()
            .filter_map(|component| {
                component
                    .temperature()
                    .map(|temperature| (component.label().to_string(), temperature))
            })
            .collect()
    });

    let mut procs: Vec<ProcInfo> = sys
        .processes()
        .values()
        .filter(|process| process.cpu_usage() >= 0.1)
        .map(|process| ProcInfo {
            pid: process.pid().as_u32(),
            name: process.name().to_string_lossy().into_owned(),
            cpu: process.cpu_usage(),
            memory: process.memory(),
        })
        .collect();
    procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    procs.truncate(8);

    Snapshot {
        seq,
        error: None,
        cpu: sys.global_cpu_usage(),
        cores,
        mem_used: sys.used_memory(),
        mem_total: sys.total_memory(),
        swap_used: sys.used_swap(),
        swap_total: sys.total_swap(),
        gpus,
        disks,
        rx_bps,
        tx_bps,
        rx_total,
        tx_total,
        temps,
        procs,
        uptime: System::uptime().unwrap_or_default(),
        load: System::load_average()
            .map(|load| (load.one, load.five, load.fifteen))
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_real_system_data() {
        let mut sys = System::new_all().unwrap();
        sys.refresh_cpu_all();
        std::thread::sleep(Duration::from_millis(50));
        sys.refresh_cpu_all();
        let disks = Disks::new_with_refreshed_list().ok();
        let snap = collect(1, &sys, None, disks.as_ref(), None, None);
        assert_eq!(snap.seq, 1);
        assert!(!snap.cores.is_empty());
        assert!(snap.mem_total > 0);
        assert!((0.0..=100.0).contains(&snap.cpu));
        if let Some(disks) = disks {
            assert_eq!(
                snap.disks.len(),
                disks.iter().filter(|d| d.total_space() > 0).count()
            );
        }
    }
}
