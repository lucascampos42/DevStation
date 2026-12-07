//! Thread de amostragem: dona dos tipos do `sysinfo` e publica `Snapshot`s.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use sysinfo::{Components, Disks, Gpus, Networks, ProcessesToUpdate, System};

use super::{CpuInfo, DiskInfo, GpuInfo, PortInfo, ProcInfo, Snapshot};

const INTERVAL: Duration = Duration::from_secs(1);
/// `ss` custa mais caro que o resto; portas bastam a cada 5 amostras.
const PORTS_EVERY: u64 = 5;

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
        let mut ports = Vec::new();
        let mut seq = 0u64;
        let mut rapl = Rapl::default();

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
            if seq == 1 || seq.is_multiple_of(PORTS_EVERY) {
                ports = read_ports();
            }
            let mut snapshot = collect(
                seq,
                &sys,
                nets.as_ref(),
                disks.as_ref(),
                comps.as_ref(),
                gpus.as_ref(),
                &ports,
            );
            snapshot.cpu_watts = rapl.watts();
            publish(&slot, snapshot);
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
    ports: &[PortInfo],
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
                let (temp, hotspot, watts) = gpu_hwmon(&gpu.pci().to_string());
                GpuInfo {
                    name,
                    usage: gpu.usage(),
                    used_memory: gpu.used_memory(),
                    total_memory: gpu.total_memory(),
                    temp,
                    hotspot,
                    watts,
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
        .map(|process| {
            let cmd = process
                .cmd()
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            ProcInfo {
                pid: process.pid().as_u32(),
                name: process.name().to_string_lossy().into_owned(),
                cmd,
                cpu: process.cpu_usage(),
                memory: process.memory(),
            }
        })
        .collect();
    procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    procs.truncate(60);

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
        ports: ports.to_vec(),
        uptime: System::uptime().unwrap_or_default(),
        load: System::load_average()
            .map(|load| (load.one, load.five, load.fifteen))
            .unwrap_or_default(),
        cpu_watts: None,
    }
}

/// Energia acumulada do pacote da CPU (Intel e AMD expõem `intel-rapl:0`).
/// Watts = diferença de energia ÷ tempo entre duas leituras.
#[derive(Default)]
struct Rapl {
    prev: Option<(u64, std::time::Instant)>,
}

impl Rapl {
    const DIR: &str = "/sys/class/powercap/intel-rapl:0";

    fn watts(&mut self) -> Option<f32> {
        let read = |file: &str| -> Option<u64> {
            std::fs::read_to_string(format!("{}/{file}", Self::DIR))
                .ok()?
                .trim()
                .parse()
                .ok()
        };
        // Sem permissão (alguns kernels restringem a root), simplesmente não há dado.
        let now = (read("energy_uj")?, std::time::Instant::now());
        let prev = self.prev.replace(now)?;
        let range = read("max_energy_range_uj").unwrap_or(u64::MAX);
        let secs = now.1.duration_since(prev.1).as_secs_f32();
        (secs > 0.0).then(|| energy_delta(prev.0, now.0, range) as f32 / 1e6 / secs)
    }
}

/// Diferença de um contador que volta a zero ao passar de `range`.
fn energy_delta(prev: u64, now: u64, range: u64) -> u64 {
    if now >= prev {
        now - prev
    } else {
        range - prev + now
    }
}

fn read_ports() -> Vec<PortInfo> {
    let Ok(out) = crate::proc::output("ss", &["-tulpnH"]) else {
        return Vec::new();
    };
    let mut ports: Vec<PortInfo> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(parse_ss_line)
        .collect();
    ports.sort_by(|a, b| (a.port, &a.proto).cmp(&(b.port, &b.proto)));
    // IPv4 e IPv6 do mesmo socket aparecem duas vezes; uma linha basta.
    ports.dedup_by(|a, b| a.port == b.port && a.proto == b.proto && a.pid == b.pid);
    ports
}

fn parse_ss_line(line: &str) -> Option<PortInfo> {
    let mut fields = line.split_whitespace();
    let proto = fields.next()?.to_string();
    let _state = fields.next()?;
    let _recv = fields.next()?;
    let _send = fields.next()?;
    let local = fields.next()?;
    let (address, port) = local.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let (process, pid) = parse_ss_process(line);
    Some(PortInfo {
        proto,
        port,
        address: address.to_string(),
        process,
        pid,
    })
}

/// `users:(("sshd",pid=812,fd=3))` -> ("sshd", 812)
fn parse_ss_process(line: &str) -> (String, u32) {
    let Some(start) = line.find("((\"") else {
        return (String::new(), 0);
    };
    let rest = &line[start + 3..];
    let (name, tail) = rest.split_once('"').unwrap_or((rest, ""));
    let pid = tail
        .split("pid=")
        .nth(1)
        .and_then(|value| {
            value
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|digits| digits.parse().ok())
        })
        .unwrap_or(0);
    (name.to_string(), pid)
}

/// Lê temperatura e hotspot da GPU via `/sys/class/hwmon` pelo endereço PCI.
#[cfg(target_os = "linux")]
fn gpu_hwmon(pci_addr: &str) -> (Option<f32>, Option<f32>, Option<f32>) {
    let Ok(entries) = std::fs::read_dir("/sys/class/hwmon") else {
        return (None, None, None);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(dev) = std::fs::canonicalize(path.join("device")) else {
            continue;
        };
        if dev.file_name().and_then(|s| s.to_str()) != Some(pci_addr) {
            continue;
        }
        let mut edge = None;
        let mut hotspot = None;
        for idx in 1..=6 {
            let Ok(raw) = std::fs::read_to_string(path.join(format!("temp{idx}_input"))) else {
                continue;
            };
            let Ok(milli) = raw.trim().parse::<f32>() else {
                continue;
            };
            let celsius = milli / 1000.0;
            let label = std::fs::read_to_string(path.join(format!("temp{idx}_label")))
                .unwrap_or_default()
                .trim()
                .to_lowercase();
            if label == "junction" || label == "hotspot" {
                hotspot = Some(celsius);
            } else if label == "edge" || label == "gpu" || (idx == 1 && label.is_empty()) {
                edge = Some(celsius);
            }
        }
        let watts = ["power1_average", "power1_input"].iter().find_map(|file| {
            let micro: f32 = std::fs::read_to_string(path.join(file))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            Some(micro / 1e6)
        });
        return (edge, hotspot, watts);
    }
    (None, None, None)
}

#[cfg(not(target_os = "linux"))]
fn gpu_hwmon(_pci_addr: &str) -> (Option<f32>, Option<f32>, Option<f32>) {
    (None, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_delta_handles_wraparound() {
        assert_eq!(energy_delta(100, 250, 1000), 150);
        assert_eq!(energy_delta(900, 50, 1000), 150);
    }

    #[test]
    fn parses_ss_lines() {
        let tcp = "tcp LISTEN 0 4096 127.0.0.1:631 0.0.0.0:* users:((\"cupsd\",pid=1234,fd=8))";
        let port = parse_ss_line(tcp).unwrap();
        assert_eq!(port.proto, "tcp");
        assert_eq!(port.port, 631);
        assert_eq!(port.address, "127.0.0.1");
        assert_eq!(port.process, "cupsd");
        assert_eq!(port.pid, 1234);

        let ipv6 = "udp UNCONN 0 0 [::]:5353 [::]:* users:((\"avahi-daemon\",pid=77,fd=12))";
        let port = parse_ss_line(ipv6).unwrap();
        assert_eq!(port.port, 5353);
        assert_eq!(port.address, "[::]");
        assert_eq!(port.process, "avahi-daemon");

        let orphan = "tcp LISTEN 0 511 *:8080 *:*";
        let port = parse_ss_line(orphan).unwrap();
        assert_eq!(port.port, 8080);
        assert_eq!(port.process, "");
        assert_eq!(port.pid, 0);
    }

    #[test]
    fn collects_real_system_data() {
        let mut sys = System::new_all().unwrap();
        sys.refresh_cpu_all();
        std::thread::sleep(Duration::from_millis(50));
        sys.refresh_cpu_all();
        let disks = Disks::new_with_refreshed_list().ok();
        let snap = collect(1, &sys, None, disks.as_ref(), None, None, &[]);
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
