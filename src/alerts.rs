//! Avisos de limiar do Monitor via `notify-send`, com espera entre repetições.

use std::time::{Duration, Instant};

use crate::format::fmt_bytes;
use crate::modules::monitor::{Snapshot, pct};

const CPU_LIMIT: f32 = 90.0;
const TEMP_LIMIT: f32 = 85.0;
const DISK_LIMIT: f32 = 90.0;
const COOLDOWN: Duration = Duration::from_secs(5 * 60);

// shortcut: limiares fixos no código; mover para settings se alguém pedir.
#[derive(Default)]
pub(crate) struct Alerts {
    pub(crate) enabled: bool,
    cpu: Option<Instant>,
    temp: Option<Instant>,
    disk: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Cpu,
    Temp,
    Disk,
}

impl Alerts {
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    pub(crate) fn check(&mut self, snap: &Snapshot) {
        if !self.enabled || snap.error.is_some() {
            return;
        }
        for (kind, title, body) in issues(snap) {
            let last = match kind {
                Kind::Cpu => &mut self.cpu,
                Kind::Temp => &mut self.temp,
                Kind::Disk => &mut self.disk,
            };
            if last.is_some_and(|at| at.elapsed() < COOLDOWN) {
                continue;
            }
            *last = Some(Instant::now());
            crate::proc::notify(title, body);
        }
    }
}

fn issues(snap: &Snapshot) -> Vec<(Kind, &'static str, String)> {
    let mut out = Vec::new();
    if snap.cpu >= CPU_LIMIT {
        out.push((
            Kind::Cpu,
            "CPU alta",
            format!("Uso da CPU em {:.0}%", snap.cpu),
        ));
    }
    if let Some((label, temperature)) = snap
        .temps
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, temperature)| *temperature >= TEMP_LIMIT)
    {
        out.push((
            Kind::Temp,
            "Temperatura alta",
            format!("{label} em {temperature:.0} °C"),
        ));
    }
    if let Some(disk) = snap
        .disks
        .iter()
        .filter(|disk| !is_ephemeral_mount(disk))
        .find(|disk| pct(disk.used, disk.total) >= DISK_LIMIT)
    {
        out.push((
            Kind::Disk,
            "Disco quase cheio",
            format!(
                "{} em {:.0}% · {} de {}",
                disk.mount,
                pct(disk.used, disk.total),
                fmt_bytes(disk.used),
                fmt_bytes(disk.total)
            ),
        ));
    }
    out
}

/// Ignora montagens somente leitura de AppImages (`/tmp/.mount_*`) e snaps.
fn is_ephemeral_mount(disk: &crate::modules::monitor::DiskInfo) -> bool {
    disk.mount.starts_with("/tmp/.mount_")
        || disk.mount.starts_with("/snap/")
        || disk.device.ends_with(".AppImage")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::monitor::DiskInfo;

    #[test]
    fn flags_only_limits_crossed() {
        let mut snap = Snapshot {
            cpu: 95.0,
            temps: vec![("cpu".to_string(), 90.0)],
            ..Snapshot::default()
        };
        snap.disks.push(DiskInfo {
            mount: "/".to_string(),
            used: 95,
            total: 100,
            ..DiskInfo::default()
        });
        let kinds: Vec<Kind> = issues(&snap).into_iter().map(|(kind, ..)| kind).collect();
        assert_eq!(kinds, vec![Kind::Cpu, Kind::Temp, Kind::Disk]);

        snap.cpu = 10.0;
        snap.temps.clear();
        snap.disks[0].used = 10;
        snap.disks.push(DiskInfo {
            device: "LM-Studio.AppImage".to_string(),
            mount: "/tmp/.mount_LM-StuNnnEKn".to_string(),
            used: 100,
            total: 100,
            ..DiskInfo::default()
        });
        assert!(issues(&snap).is_empty());
        assert!(issues(&snap).is_empty());
    }
}
