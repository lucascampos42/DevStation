//! Módulos do DevStation.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(crate) mod docker;
pub(crate) mod gpu;
pub(crate) mod history;
pub(crate) mod keyboard;
pub(crate) mod monitor;
pub(crate) mod mouse;
pub(crate) mod repos;
pub(crate) mod rgb;
pub(crate) mod services;
pub(crate) mod system;
pub(crate) mod tools;
pub(crate) mod vms;

/// Chama `work` já e depois a cada `every`, só enquanto `active` estiver ligado.
/// Ao religar, chama na hora se o intervalo já passou.
fn poll(active: Arc<AtomicBool>, every: Duration, mut work: impl FnMut() + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            work();
            let done = Instant::now();
            while done.elapsed() < every || !active.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    });
}
