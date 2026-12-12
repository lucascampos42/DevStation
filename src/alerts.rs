//! Avisos de limiar do Monitor via `notify-send`, com espera entre repetições.

use std::time::{Duration, Instant};

use crate::format::fmt_bytes;
use crate::modules::monitor::{Snapshot, pct};

const COOLDOWN: Duration = Duration::from_secs(5 * 60);

pub(crate) struct Alerts {
    pub(crate) enabled: bool,
    pub(crate) cpu_limit: f32,
    pub(crate) temp_limit: f32,
    pub(crate) disk_limit: f32,
    /// "Silenciar por 1 h": os avisos voltam sozinhos ao vencer.
    muted_until: Option<Instant>,
    cpu: Option<Instant>,
    temp: Option<Instant>,
    disk: Option<Instant>,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            enabled: true,
            cpu_limit: 90.0,
            temp_limit: 85.0,
            disk_limit: 90.0,
            muted_until: None,
            cpu: None,
            temp: None,
            disk: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Cpu,
    Temp,
    Disk,
}

impl Alerts {
    pub(crate) fn new(enabled: bool, cpu: f32, temp: f32, disk: f32) -> Self {
        Self {
            enabled,
            cpu_limit: cpu,
            temp_limit: temp,
            disk_limit: disk,
            ..Self::default()
        }
    }

    pub(crate) fn mute(&mut self) {
        self.muted_until = Some(Instant::now() + Duration::from_secs(60 * 60));
    }

    pub(crate) fn muted_for(&self) -> Option<Duration> {
        self.muted_until
            .and_then(|until| until.checked_duration_since(Instant::now()))
    }

    pub(crate) fn check(&mut self, snap: &Snapshot) {
        if !self.enabled || snap.error.is_some() || self.muted_for().is_some() {
            return;
        }
        for (kind, title, body) in issues(snap, self.cpu_limit, self.temp_limit, self.disk_limit) {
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

fn issues(
    snap: &Snapshot,
    cpu_limit: f32,
    temp_limit: f32,
    disk_limit: f32,
) -> Vec<(Kind, &'static str, String)> {
    let mut out = Vec::new();
    if snap.cpu >= cpu_limit {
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
        .filter(|(_, temperature)| *temperature >= temp_limit)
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
        .find(|disk| pct(disk.used, disk.total) >= disk_limit)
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
        let kinds: Vec<Kind> = issues(&snap, 90.0, 85.0, 90.0)
            .into_iter()
            .map(|(kind, ..)| kind)
            .collect();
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
        assert!(issues(&snap, 90.0, 85.0, 90.0).is_empty());
    }

    #[test]
    fn custom_limits_change_the_trigger() {
        let snap = Snapshot {
            cpu: 60.0,
            ..Snapshot::default()
        };
        assert!(issues(&snap, 90.0, 85.0, 90.0).is_empty());
        assert_eq!(issues(&snap, 50.0, 85.0, 90.0).len(), 1);
    }

    #[test]
    fn defaults_cover_settings_fallbacks() {
        let alerts = Alerts::default();
        assert_eq!(
            (alerts.cpu_limit, alerts.temp_limit, alerts.disk_limit),
            (90.0, 85.0, 90.0)
        );
        assert!(alerts.enabled);
    }
}
