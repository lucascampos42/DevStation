//! Procura versão nova nas releases do GitHub do próprio projeto.
//! Usa o `curl` do sistema (Linux e Windows 10+ já trazem) para não puxar
//! um cliente HTTP só para isto.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Release {
    pub(crate) version: String,
    pub(crate) url: String,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    html_url: String,
}

/// Verifica ao abrir e a cada 6 h enquanto `enabled` estiver ligado.
pub(crate) fn spawn(
    enabled: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
) -> Arc<Mutex<Option<Release>>> {
    let slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    std::thread::spawn(move || {
        loop {
            if enabled.load(Ordering::Relaxed)
                && let Some(release) = latest()
                && newer(env!("CARGO_PKG_VERSION"), &release.version)
            {
                if let Ok(mut guard) = out.lock() {
                    *guard = Some(release);
                }
                ctx.request_repaint();
            }
            std::thread::sleep(EVERY);
        }
    });
    slot
}

fn latest() -> Option<Release> {
    let repo = env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/")?;
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    // `gh` logado tem limite de 5000/h; sem ele, o curl anônimo tem 60/h por IP.
    let raw = crate::proc::run("gh", &["api", &format!("repos/{repo}/releases/latest")])
        .or_else(|_| {
            crate::proc::run(
                "curl",
                &[
                    "-fsSL",
                    "--max-time",
                    "15",
                    "-H",
                    "Accept: application/vnd.github+json",
                    &url,
                ],
            )
        })
        .ok()?;
    let latest: Latest = serde_json::from_str(&raw).ok()?;
    Some(Release {
        version: latest.tag_name.trim_start_matches('v').to_string(),
        url: latest.html_url,
    })
}

/// `latest` é maior que `current`? Compara número a número ("0.10.0" > "0.9.3").
fn newer(current: &str, latest: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        v.trim_start_matches('v')
            .split(['.', '-', '+'])
            .map_while(|part| part.parse().ok())
            .collect()
    };
    parse(latest) > parse(current)
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn compares_versions_numerically() {
        assert!(newer("0.1.0", "0.1.1"));
        assert!(newer("0.9.3", "v0.10.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("1.0.0", "0.9.9"));
        assert!(newer("0.1.0", "1.0.0-beta"));
    }
}
