//! Monitor do sistema: amostras em segundo plano e estado exibido na UI.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui;

mod sampler;
mod ui;

/// Com a tela aberta há uma amostra por segundo: os históricos cobrem 60 s.
pub(crate) const HISTORY: usize = 60;

#[derive(Clone, Default)]
pub(crate) struct CpuInfo {
    pub(crate) usage: f32,
    pub(crate) frequency: u64,
}

#[derive(Clone, Default)]
pub(crate) struct GpuInfo {
    pub(crate) name: String,
    pub(crate) usage: Option<f32>,
    pub(crate) used_memory: Option<u64>,
    pub(crate) total_memory: Option<u64>,
    pub(crate) temp: Option<f32>,
    pub(crate) hotspot: Option<f32>,
    /// Consumo em watts (hwmon `power1_average`/`power1_input`).
    pub(crate) watts: Option<f32>,
}

#[derive(Clone, Default)]
pub(crate) struct DiskInfo {
    pub(crate) device: String,
    pub(crate) mount: String,
    pub(crate) used: u64,
    pub(crate) total: u64,
    pub(crate) read_bps: u64,
    pub(crate) write_bps: u64,
}

/// Interface de rede, como o `ip -brief addr` mostra.
#[derive(Clone, Default)]
pub(crate) struct Iface {
    pub(crate) name: String,
    pub(crate) state: String,
    pub(crate) addresses: Vec<String>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct PortInfo {
    pub(crate) proto: String,
    pub(crate) port: u16,
    pub(crate) address: String,
    pub(crate) process: String,
    pub(crate) pid: u32,
}

#[derive(Clone, Default)]
pub(crate) struct ProcInfo {
    pub(crate) pid: u32,
    pub(crate) name: String,
    pub(crate) cmd: String,
    pub(crate) cpu: f32,
    pub(crate) memory: u64,
}

/// Tudo que a UI precisa, já em números e strings: nada de tipos do `sysinfo`
/// aqui, porque `Gpus` não é `Send` e fica preso na thread de amostragem.
#[derive(Clone, Default)]
pub(crate) struct Snapshot {
    pub(crate) seq: u64,
    pub(crate) error: Option<String>,
    pub(crate) cpu: f32,
    pub(crate) cores: Vec<CpuInfo>,
    pub(crate) mem_used: u64,
    pub(crate) mem_total: u64,
    pub(crate) swap_used: u64,
    pub(crate) swap_total: u64,
    pub(crate) gpus: Vec<GpuInfo>,
    pub(crate) disks: Vec<DiskInfo>,
    pub(crate) ifaces: Vec<Iface>,
    /// Servidores DNS de `/etc/resolv.conf`.
    pub(crate) dns: Vec<String>,
    pub(crate) rx_bps: u64,
    pub(crate) tx_bps: u64,
    pub(crate) rx_total: u64,
    pub(crate) tx_total: u64,
    pub(crate) temps: Vec<(String, f32)>,
    pub(crate) procs: Vec<ProcInfo>,
    pub(crate) ports: Vec<PortInfo>,
    pub(crate) uptime: u64,
    pub(crate) load: (f64, f64, f64),
    /// Consumo do pacote da CPU em watts (RAPL), quando legível.
    pub(crate) cpu_watts: Option<f32>,
}

pub(crate) struct Monitor {
    slot: Arc<Mutex<Option<Snapshot>>>,
    /// Intervalo de amostragem em ms; a UI abaixa quando a tela não interessa.
    speed: Arc<AtomicU64>,
    seen: u64,
    pub(crate) cpu_hist: VecDeque<f32>,
    pub(crate) mem_hist: VecDeque<f32>,
    pub(crate) rx_hist: VecDeque<f32>,
    pub(crate) tx_hist: VecDeque<f32>,
    pub(crate) gpu_selected: usize,
    pub(crate) show_cores: bool,
    pub(crate) show_procs: bool,
    pub(crate) show_ports: bool,
    pub(crate) show_net: bool,
    /// Filtro de nome/comando na janela de Processos.
    pub(crate) proc_filter: String,
    /// Ordena a janela de Processos por memória em vez de CPU.
    pub(crate) proc_sort_mem: bool,
    /// PID aguardando o segundo clique de "Encerrar".
    pub(crate) confirm_kill: Option<u32>,
    /// PID que já recebeu SIGTERM; o próximo clique manda SIGKILL.
    pub(crate) force_kill: Option<u32>,
    pub(crate) kill_msg: Option<String>,
    /// Janela de saúde SMART dos discos.
    pub(crate) show_smart: bool,
    /// Dispositivo aguardando a confirmação do `smartctl` via pkexec.
    pub(crate) smart_device: Option<String>,
    pub(crate) smart_request: Option<crate::ui::modals::ConfirmRequest>,
    /// (dispositivo, saída do smartctl) da última consulta.
    pub(crate) smart: Arc<Mutex<Option<(String, String)>>>,
}

impl Monitor {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let speed = Arc::new(AtomicU64::new(1000));
        sampler::spawn(slot.clone(), ctx, speed.clone());
        Self {
            slot,
            speed,
            seen: 0,
            cpu_hist: VecDeque::with_capacity(HISTORY),
            mem_hist: VecDeque::with_capacity(HISTORY),
            rx_hist: VecDeque::with_capacity(HISTORY),
            tx_hist: VecDeque::with_capacity(HISTORY),
            gpu_selected: 0,
            show_cores: false,
            show_procs: false,
            show_ports: false,
            show_net: false,
            proc_filter: String::new(),
            proc_sort_mem: false,
            confirm_kill: None,
            force_kill: None,
            kill_msg: None,
            show_smart: false,
            smart_device: None,
            smart_request: None,
            smart: Arc::default(),
        }
    }

    /// 1 s no Monitor, 3 s nos outros módulos, 15 s com a janela escondida.
    pub(crate) fn set_interval(&self, ms: u64) {
        self.speed.store(ms.clamp(250, 60_000), Ordering::Relaxed);
    }

    pub(crate) fn core_count(&self) -> usize {
        self.slot
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|snap| snap.cores.len()))
            .unwrap_or(0)
    }

    pub(crate) fn snapshot(&self) -> Option<Snapshot> {
        self.slot.lock().ok()?.clone()
    }

    /// Resumo de uma linha para a barra de status.
    pub(crate) fn headline(&self) -> Option<String> {
        let guard = self.slot.lock().ok()?;
        let snap = guard.as_ref()?;
        if let Some(error) = &snap.error {
            return Some(error.clone());
        }
        let gpu = match snap.gpus.first().and_then(|gpu| gpu.usage) {
            Some(usage) => format!("{usage:.0}%"),
            None => "N/A".to_string(),
        };
        Some(format!(
            "CPU {:.0}% · RAM {:.0}% · GPU {gpu} · ↓ {} ↑ {}",
            snap.cpu,
            pct(snap.mem_used, snap.mem_total),
            crate::format::fmt_rate(snap.rx_bps),
            crate::format::fmt_rate(snap.tx_bps),
        ))
    }

    /// Devolve o snapshot atual e alimenta os históricos quando há amostra nova.
    fn latest(&mut self) -> Option<Snapshot> {
        let snapshot = self.slot.lock().ok()?.clone()?;
        if snapshot.seq != self.seen {
            self.seen = snapshot.seq;
            push(&mut self.cpu_hist, snapshot.cpu);
            push(
                &mut self.mem_hist,
                pct(snapshot.mem_used, snapshot.mem_total),
            );
            push(&mut self.rx_hist, snapshot.rx_bps as f32);
            push(&mut self.tx_hist, snapshot.tx_bps as f32);
        }
        Some(snapshot)
    }
}

fn push(hist: &mut VecDeque<f32>, value: f32) {
    if hist.len() == HISTORY {
        hist.pop_front();
    }
    hist.push_back(value);
}

pub(crate) fn pct(used: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        used as f32 * 100.0 / total as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_handles_zero_total() {
        assert_eq!(pct(10, 0), 0.0);
        assert!((pct(1, 4) - 25.0).abs() < f32::EPSILON);
    }

    #[test]
    fn history_keeps_last_60() {
        let mut hist = VecDeque::new();
        for i in 0..HISTORY + 5 {
            push(&mut hist, i as f32);
        }
        assert_eq!(hist.len(), HISTORY);
        assert_eq!(hist.front().copied(), Some(5.0));
        assert_eq!(hist.back().copied(), Some((HISTORY + 4) as f32));
    }
}
