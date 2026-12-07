//! Gerenciador Docker: containers, imagens, volumes e logs via CLI.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;

use crate::ui::modals::ConfirmRequest;

mod cli;
mod ui;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Containers,
    Images,
    Volumes,
}

impl Tab {
    pub(crate) fn index(self) -> usize {
        match self {
            Tab::Containers => 0,
            Tab::Images => 1,
            Tab::Volumes => 2,
        }
    }

    pub(crate) fn from_index(index: usize) -> Self {
        match index {
            1 => Tab::Images,
            2 => Tab::Volumes,
            _ => Tab::Containers,
        }
    }
}

#[derive(Clone)]
pub(crate) enum Action {
    Start(String),
    Stop(String),
    Restart(String),
    RemoveContainer(String),
    RemoveImage(String),
    RemoveVolume(String),
    PruneImages,
    PruneVolumes,
}

impl Action {
    fn verb(&self) -> &'static str {
        match self {
            Action::Start(_) => "Iniciando",
            Action::Stop(_) => "Parando",
            Action::Restart(_) => "Reiniciando",
            Action::RemoveContainer(_) => "Removendo container",
            Action::RemoveImage(_) => "Removendo imagem",
            Action::RemoveVolume(_) => "Removendo volume",
            Action::PruneImages => "Limpando imagens sem uso",
            Action::PruneVolumes => "Limpando volumes sem uso",
        }
    }

    fn done(&self) -> String {
        match self {
            Action::Start(_) => "Container iniciado".to_string(),
            Action::Stop(_) => "Container parado".to_string(),
            Action::Restart(_) => "Container reiniciado".to_string(),
            Action::RemoveContainer(_) => "Container removido".to_string(),
            Action::RemoveImage(_) => "Imagem removida".to_string(),
            Action::RemoveVolume(_) => "Volume removido".to_string(),
            Action::PruneImages => "Imagens sem uso removidas".to_string(),
            Action::PruneVolumes => "Volumes sem uso removidos".to_string(),
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Container {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) image: String,
    pub(crate) state: String,
    pub(crate) status: String,
    pub(crate) ports: String,
    pub(crate) cpu: Option<f32>,
    pub(crate) mem_used: Option<u64>,
    pub(crate) mem_limit: Option<u64>,
}

impl Container {
    pub(crate) fn running(&self) -> bool {
        self.state == "running"
    }
}

#[derive(Clone, Default)]
pub(crate) struct Image {
    pub(crate) id: String,
    pub(crate) repository: String,
    pub(crate) tag: String,
    pub(crate) size: String,
    pub(crate) created: String,
}

#[derive(Clone, Default)]
pub(crate) struct Volume {
    pub(crate) name: String,
    pub(crate) driver: String,
    pub(crate) mountpoint: String,
}

#[derive(Clone, Default)]
pub(crate) struct Lists {
    pub(crate) containers: Vec<Container>,
    pub(crate) images: Vec<Image>,
    pub(crate) volumes: Vec<Volume>,
    pub(crate) error: Option<String>,
    pub(crate) seq: u64,
}

pub(crate) struct Docker {
    pub(crate) tab: Tab,
    pub(crate) selected: Option<String>,
    lists: Arc<Mutex<Lists>>,
    logs: Arc<Mutex<Option<(String, String)>>>,
    action: Arc<Mutex<Option<String>>>,
    pending: Option<Action>,
    confirm: Option<ConfirmRequest>,
    ctx: egui::Context,
}

impl Docker {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let lists = Arc::new(Mutex::new(Lists::default()));
        spawn_refresh(lists.clone(), ctx.clone());
        Self {
            tab: Tab::Containers,
            selected: None,
            lists,
            logs: Arc::new(Mutex::new(None)),
            action: Arc::new(Mutex::new(None)),
            pending: None,
            confirm: None,
            ctx,
        }
    }

    pub(crate) fn entries(&self) -> Vec<Container> {
        self.lists
            .lock()
            .ok()
            .map(|guard| guard.containers.clone())
            .unwrap_or_default()
    }

    pub(crate) fn action_message(&self) -> Option<String> {
        self.action.lock().ok().and_then(|guard| guard.clone())
    }

    /// Abre um shell interativo dentro do container num terminal novo.
    pub(crate) fn open_shell(&self, id: &str) {
        // Script fixo: tenta bash e cai para sh (imagens alpine/distroless-lite).
        let argv: Vec<String> = [
            "docker",
            "exec",
            "-it",
            id,
            "sh",
            "-c",
            "command -v bash >/dev/null 2>&1 && exec bash || exec sh",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let text = crate::proc::spawn_in_terminal(&argv, None).unwrap_or_else(|e| e);
        if let Ok(mut guard) = self.action.lock() {
            *guard = Some(text);
        }
    }

    /// Relê as três listas agora, sem esperar o ciclo de 3 s.
    pub(crate) fn refresh(&self) {
        collect_once(self.lists.clone(), self.ctx.clone());
    }

    /// Ações que pedem confirmação passam por `ask`; iniciar é imediato.
    pub(crate) fn ask(&mut self, action: Action, subject: &str) {
        let (heading, label, danger) = match &action {
            Action::Start(_) => return self.run_action(action),
            Action::Stop(_) => ("Parar o container?", "Parar", true),
            Action::Restart(_) => ("Reiniciar o container?", "Reiniciar", true),
            Action::RemoveContainer(_) => ("Remover o container?", "Remover", true),
            Action::RemoveImage(_) => ("Remover a imagem?", "Remover", true),
            Action::RemoveVolume(_) => ("Remover o volume?", "Remover", true),
            Action::PruneImages => ("Limpar imagens sem uso?", "Limpar", false),
            Action::PruneVolumes => ("Limpar volumes sem uso?", "Limpar", true),
        };
        let body = match &action {
            Action::RemoveContainer(_) => format!(
                "{subject}\n\nO container e o sistema de arquivos dele são removidos. Os volumes ficam."
            ),
            Action::RemoveImage(_) => {
                format!("{subject}\n\nCamadas usadas por outros containers são mantidas.")
            }
            Action::RemoveVolume(_) => {
                format!("{subject}\n\nOs dados do volume são apagados de vez.")
            }
            Action::PruneImages => "Remove imagens sem tag e sem container associado.".to_string(),
            Action::PruneVolumes => {
                "Remove volumes sem nenhum container usando. Os dados são apagados.".to_string()
            }
            _ => subject.to_string(),
        };
        self.pending = Some(action);
        self.confirm = Some(ConfirmRequest {
            heading: heading.to_string(),
            body,
            action: label.to_string(),
            danger,
        });
    }

    fn run_action(&mut self, action: Action) {
        let slot = self.action.clone();
        let ctx = self.ctx.clone();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(format!("{}…", action.verb()));
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let message = match cli::act(&action) {
                Ok(out) if out.is_empty() => action.done(),
                Ok(out) => out,
                Err(err) => format!("Falha: {err:#}"),
            };
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(message);
            }
            ctx.request_repaint();
        });
    }

    pub(crate) fn select(&mut self, id: &str) {
        self.selected = Some(id.to_string());
        self.tab = Tab::Containers;
        self.load_logs(id);
    }

    fn load_logs(&mut self, id: &str) {
        if let Ok(guard) = self.logs.lock()
            && guard.as_ref().is_some_and(|(slot_id, _)| slot_id == id)
        {
            return;
        }
        let slot = self.logs.clone();
        let ctx = self.ctx.clone();
        let id = id.to_string();
        if let Ok(mut guard) = slot.lock() {
            *guard = Some((id.clone(), "Carregando…".to_string()));
        }
        ctx.request_repaint();
        std::thread::spawn(move || {
            let text =
                cli::logs(&id).unwrap_or_else(|err| format!("Falha ao ler os logs: {err:#}"));
            if let Ok(mut guard) = slot.lock() {
                *guard = Some((id, text));
            }
            ctx.request_repaint();
        });
    }
}

fn spawn_refresh(lists: Arc<Mutex<Lists>>, ctx: egui::Context) {
    std::thread::spawn(move || {
        loop {
            collect_into(&lists);
            ctx.request_repaint();
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

fn collect_once(lists: Arc<Mutex<Lists>>, ctx: egui::Context) {
    std::thread::spawn(move || {
        collect_into(&lists);
        ctx.request_repaint();
    });
}

fn collect_into(lists: &Arc<Mutex<Lists>>) {
    let result = cli::collect();
    if let Ok(mut guard) = lists.lock() {
        guard.seq += 1;
        match result {
            Ok((containers, images, volumes)) => {
                guard.containers = containers;
                guard.images = images;
                guard.volumes = volumes;
                guard.error = None;
            }
            Err(err) => guard.error = Some(format!("{err:#}")),
        }
    }
}
