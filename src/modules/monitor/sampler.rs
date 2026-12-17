//! Thread de amostragem: dona dos tipos do `sysinfo` e publica `Snapshot`s.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use sysinfo::{
    Components, Disks, Gpus, Networks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
};

use super::{CpuInfo, DiskInfo, GpuInfo, Iface, PortInfo, ProcInfo, Snapshot};

/// `ss` custa mais caro que o resto; portas bastam a cada 5 amostras.
const PORTS_EVERY: u64 = 5;

pub(crate) fn spawn(slot: Arc<Mutex<Option<Snapshot>>>, ctx: egui::Context, speed: Arc<AtomicU64>) {
    std::thread::spawn(move || {
        let mut sys = match System::new() {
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
        refresh_processes(&mut sys);
        std::thread::sleep(Duration::from_millis(300));

        // `Gpus` não é `Send`: nasce e morre dentro desta thread.
        let mut nets = Networks::new_with_refreshed_list().ok();
        let mut disks = Disks::new_with_refreshed_list().ok();
        let mut comps = Components::new_with_refreshed_list().ok();
        let mut gpus = Gpus::new_with_refreshed_list().ok();
        let mut ports = Vec::new();
        let mut ifaces = Vec::new();
        let mut dns = Vec::new();
        let mut seq = 0u64;
        let mut rapl = Rapl::default();
        let mut last = Instant::now();

        loop {
            sys.refresh_cpu_all();
            sys.refresh_memory();
            refresh_processes(&mut sys);
            if let Some(nets) = nets.as_mut() {
                nets.refresh(true);
            }
            if let Some(disks) = disks.as_mut() {
                disks.refresh(true);
            }
            let secs = last.elapsed().as_secs_f64();
            last = Instant::now();
            if let Some(comps) = comps.as_mut() {
                comps.refresh(true);
            }
            if let Some(gpus) = gpus.as_mut() {
                gpus.refresh(true);
            }

            seq += 1;
            if seq == 1 || seq.is_multiple_of(PORTS_EVERY) {
                ports = read_ports();
                // O `netstat` do Windows só dá o PID.
                for port in ports
                    .iter_mut()
                    .filter(|p| p.pid > 0 && p.process.is_empty())
                {
                    if let Some(process) = sys.process(sysinfo::Pid::from_u32(port.pid)) {
                        port.process = process.name().to_string_lossy().into_owned();
                    }
                }
                ifaces = read_ifaces();
                dns = read_dns();
            }
            let mut snapshot = collect(
                seq,
                secs,
                &sys,
                nets.as_ref(),
                disks.as_ref(),
                comps.as_ref(),
                gpus.as_ref(),
                Extras {
                    ports: &ports,
                    ifaces: &ifaces,
                    dns: &dns,
                },
            );
            snapshot.cpu_watts = rapl.watts();
            publish(&slot, snapshot);
            ctx.request_repaint();
            sleep_interval(&speed);
        }
    });
}

/// Só processos: por padrão o `sysinfo` lê também cada thread, que aparecia na lista
/// como um processo repetido e custava a maior parte da coleta.
fn refresh_processes(sys: &mut System) {
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .without_tasks()
            .with_cpu()
            .with_memory()
            .with_cmd(UpdateKind::OnlyIfNotSet),
    );
}

/// Dorme em passos curtos para reagir à troca de tela sem amostrar demais.
fn sleep_interval(speed: &AtomicU64) {
    let start = Instant::now();
    // Relê o intervalo a cada passo: voltar ao Monitor não espera o resto dos 15 s.
    while let Some(left) =
        Duration::from_millis(speed.load(Ordering::Relaxed)).checked_sub(start.elapsed())
    {
        std::thread::sleep(left.min(Duration::from_millis(250)));
    }
}

fn publish(slot: &Arc<Mutex<Option<Snapshot>>>, snapshot: Snapshot) {
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(snapshot);
    }
}

/// Dados lidos a cada 5 amostras, agrupados para não inflar `collect`.
#[derive(Clone, Copy)]
struct Extras<'a> {
    ports: &'a [PortInfo],
    ifaces: &'a [Iface],
    dns: &'a [String],
}

/// Bytes desde a última leitura → B/s. Leituras coladas (a primeira) não dão
/// taxa confiável.
fn per_second(bytes: u64, secs: f64) -> u64 {
    if secs < 0.1 {
        return 0;
    }
    (bytes as f64 / secs) as u64
}

#[allow(clippy::too_many_arguments)]
fn collect(
    seq: u64,
    secs: f64,
    sys: &System,
    nets: Option<&Networks>,
    disks: Option<&Disks>,
    comps: Option<&Components>,
    gpus: Option<&Gpus>,
    extras: Extras<'_>,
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
        (
            per_second(rx, secs),
            per_second(tx, secs),
            rx_total,
            tx_total,
        )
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
                    read_bps: per_second(usage.read_bytes, secs),
                    write_bps: per_second(usage.written_bytes, secs),
                }
            })
            .collect()
    });

    let gpus: Vec<GpuInfo> = gpus.map_or_else(Vec::new, |gpus| {
        gpus.iter()
            .map(|gpu| {
                // Só o modelo: com o fabricante na frente, duas placas AMD ficavam com o
                // mesmo nome cortado.
                let name = [gpu.model(), gpu.vendor()]
                    .into_iter()
                    .flatten()
                    .find(|name| !name.trim().is_empty())
                    .unwrap_or("GPU")
                    .to_string();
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
                    .filter(|temperature| plausible_temp(*temperature))
                    .map(|temperature| (component.label().to_string(), temperature))
            })
            .collect()
    });

    let procs = collect_procs(sys);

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
        ifaces: extras.ifaces.to_vec(),
        dns: extras.dns.to_vec(),
        rx_bps,
        tx_bps,
        rx_total,
        tx_total,
        temps,
        procs,
        ports: extras.ports.to_vec(),
        uptime: System::uptime().unwrap_or_default(),
        load: System::load_average()
            .map(|load| (load.one, load.five, load.fifteen))
            .unwrap_or_default(),
        cpu_watts: None,
    }
}

/// Top por CPU mais top por memória: um processo parado que come RAM não some.
fn collect_procs(sys: &System) -> Vec<ProcInfo> {
    let rows: Vec<(u32, f32, u64)> = sys
        .processes()
        .iter()
        .map(|(pid, process)| (pid.as_u32(), process.cpu_usage(), process.memory()))
        .collect();
    let ids = pick_proc_ids(rows);
    let mut procs: Vec<ProcInfo> = ids
        .into_iter()
        .filter_map(|pid| sys.process(sysinfo::Pid::from_u32(pid)))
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
    procs
}

/// Sensores desconectados dos Super I/O (AUXTIN, por exemplo) devolvem 127 °C,
/// o valor sentinela 0x7F. Nenhuma peça viva chega a 125 °C: descarta a leitura
/// para não poluir a lista nem disparar "Temperatura alta".
fn plausible_temp(temperature: f32) -> bool {
    temperature.is_finite() && temperature < 125.0
}

/// Até 60 por CPU e até 20 por memória, sem repetir PID.
fn pick_proc_ids(mut rows: Vec<(u32, f32, u64)>) -> Vec<u32> {
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut ids: Vec<u32> = rows.iter().take(60).map(|row| row.0).collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.2));
    for (pid, _, _) in rows.iter().take(20) {
        if !ids.contains(pid) {
            ids.push(*pid);
        }
    }
    ids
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
    let mut ports: Vec<PortInfo> = if cfg!(target_os = "windows") {
        let Ok(out) = crate::proc::output("netstat", &["-ano"]) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(parse_netstat_line)
            .collect()
    } else {
        let Ok(out) = crate::proc::output("ss", &["-tulpnH"]) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(parse_ss_line)
            .collect()
    };
    ports.sort_by(|a, b| (a.port, &a.proto).cmp(&(b.port, &b.proto)));
    // IPv4 e IPv6 do mesmo socket aparecem duas vezes; uma linha basta.
    ports.dedup_by(|a, b| a.port == b.port && a.proto == b.proto && a.pid == b.pid);
    ports
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn parse_netstat_line(line: &str) -> Option<PortInfo> {
    let mut fields = line.split_whitespace();
    let proto = fields.next()?.to_ascii_lowercase();
    if proto != "tcp" && proto != "udp" {
        return None;
    }
    let local = fields.next()?;
    let (address, port) = local.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let foreign = fields.next()?;
    let third = fields.next()?;
    let pid_str = if proto == "tcp" {
        // O nome do estado muda com o idioma do Windows; a porta remota 0, não.
        if !foreign.ends_with(":0") {
            return None;
        }
        fields.next()?
    } else {
        third
    };
    let pid: u32 = pid_str.parse().ok()?;
    Some(PortInfo {
        proto,
        port,
        address: address.to_string(),
        process: String::new(),
        pid,
    })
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

/// `ip -brief addr`: "wlan0 UP 192.168.0.5/24 fe80::1/64".
fn read_ifaces() -> Vec<Iface> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let Ok(out) = crate::proc::output("ip", &["-brief", "addr", "show"]) else {
        return Vec::new();
    };
    parse_ifaces(&String::from_utf8_lossy(&out.stdout))
}

fn parse_ifaces(raw: &str) -> Vec<Iface> {
    raw.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?.to_string();
            let state = fields.next()?.to_string();
            Some(Iface {
                name,
                state,
                addresses: fields.map(str::to_string).collect(),
            })
        })
        .collect()
}

fn read_dns() -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string("/etc/resolv.conf") else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| line.trim().strip_prefix("nameserver "))
        .map(|server| server.trim().to_string())
        .filter(|server| !server.is_empty())
        .collect()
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
    fn parses_ip_brief_lines() {
        let raw = "lo UNKNOWN 127.0.0.1/8 ::1/128\n\
                   wlan0 UP 192.168.0.5/24 fe80::1234/64\n\
                   wg0 UNKNOWN 10.8.0.2/24\n";
        let ifaces = parse_ifaces(raw);
        assert_eq!(ifaces.len(), 3);
        assert_eq!(ifaces[1].name, "wlan0");
        assert_eq!(ifaces[1].state, "UP");
        assert_eq!(ifaces[1].addresses, vec!["192.168.0.5/24", "fe80::1234/64"]);
        assert!(ifaces[2].addresses.contains(&"10.8.0.2/24".to_string()));
    }

    #[test]
    fn keeps_top_cpu_and_memory_processes() {
        let mut rows: Vec<(u32, f32, u64)> =
            (0..80).map(|pid| (pid, 80.0 - pid as f32, 1)).collect();
        // PID 100 é ocioso, mas o que mais come memória.
        rows.push((100, 0.0, 9_000_000));
        let ids = pick_proc_ids(rows);
        assert!(ids.contains(&0));
        assert!(ids.contains(&100));
        assert!(ids.len() <= 81);
    }

    #[test]
    fn ignores_ghost_temperature_readings() {
        assert!(plausible_temp(42.0));
        assert!(plausible_temp(90.0));
        assert!(!plausible_temp(125.0));
        assert!(!plausible_temp(127.0));
        assert!(!plausible_temp(f32::NAN));
    }

    #[test]
    fn rates_follow_the_real_interval() {
        assert_eq!(per_second(3_000, 3.0), 1_000);
        assert_eq!(per_second(15_000, 15.0), 1_000);
        assert_eq!(per_second(500, 0.001), 0);
    }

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
    fn parses_netstat_lines() {
        let tcp = "  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1234";
        let port = parse_netstat_line(tcp).unwrap();
        assert_eq!(
            (port.proto.as_str(), port.port, port.pid),
            ("tcp", 135, 1234)
        );

        let udp = "  UDP    [::]:5353              *:*                                    5678";
        let port = parse_netstat_line(udp).unwrap();
        assert_eq!(
            (port.proto.as_str(), port.port, port.pid),
            ("udp", 5353, 5678)
        );

        let german = "  TCP    0.0.0.0:80    0.0.0.0:0    ABHÖREN    42";
        assert_eq!(parse_netstat_line(german).unwrap().pid, 42);

        let estab = "  TCP    192.168.0.5:51234      1.1.1.1:443            ESTABLISHED     999";
        assert!(parse_netstat_line(estab).is_none());
    }

    #[test]
    fn collects_real_system_data() {
        let mut sys = System::new().unwrap();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        std::thread::sleep(Duration::from_millis(50));
        sys.refresh_cpu_all();
        refresh_processes(&mut sys);
        assert!(!sys.processes().is_empty());
        assert!(sys.processes().values().all(|p| {
            // As do kernel são processos de verdade para o `ps`.
            p.thread_kind() != Some(sysinfo::ThreadKind::Userland)
        }));
        let disks = Disks::new_with_refreshed_list().ok();
        let snap = collect(
            1,
            1.0,
            &sys,
            None,
            disks.as_ref(),
            None,
            None,
            Extras {
                ports: &[],
                ifaces: &[],
                dns: &[],
            },
        );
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
