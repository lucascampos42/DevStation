//! Verificador de versão do chathist: desligado enquanto o histórico está
//! embutido no DevStation, para não consultar o GitHub em nome de outro app.

use std::sync::{Arc, Mutex};

use eframe::egui;

#[derive(Clone)]
pub(crate) struct Release {
    pub(crate) tag: String,
    pub(crate) url: String,
}

pub(crate) fn spawn(_ctx: egui::Context) -> Arc<Mutex<Option<Release>>> {
    Arc::new(Mutex::new(None))
}
