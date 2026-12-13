use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Preferências que sobrevivem ao fechamento do app. Tudo é opcional: sem
/// arquivo (ou com JSON inválido) o app abre com os valores padrão.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `system`, `light` ou `dark`.
    pub theme: String,
    /// Cor de destaque: blue, green, amber, purple ou pink.
    pub accent: String,
    /// Largura e altura em pontos, como o egui informa.
    pub window: Option<[f32; 2]>,
    /// Chave do módulo aberto por último.
    pub module: String,
    /// Pasta varrida pelo gerenciador de repositórios.
    pub repos_root: String,
    /// Rail da esquerda mostrando os nomes dos módulos.
    pub rail_expanded: bool,
    /// Organizações do GitHub mostradas no seletor da aba GitHub.
    pub github_orgs: Vec<String>,
    /// Avisos do sistema para PRs e issues novos nos projetos observados.
    pub github_watch: WatchConfig,
    /// Favoritos fixados no topo: caminhos locais e `dono/nome` do GitHub.
    pub repo_favorites: Vec<String>,
    pub github_favorites: Vec<String>,
    /// Comando do editor padrão (ex.: `code`, `antigravity`, `trae`).
    pub editor: String,
    /// Avisos do Monitor (CPU, temperatura, disco).
    pub monitor_alerts: bool,
    /// Limiares dos avisos do Monitor, em % ou °C.
    pub alert_cpu: f32,
    pub alert_temp: f32,
    pub alert_disk: f32,
    /// Procurar versão nova nas releases do GitHub.
    pub check_updates: bool,
    /// Última versão já avisada, para não repetir a notificação.
    pub update_notified: String,
    /// Pasta onde o módulo VMs grava os backups.
    pub vm_backup_dir: String,
    /// Usa a barra de título do sistema em vez da barra própria do app.
    pub system_titlebar: bool,
    /// Ao fechar a janela: `ask`, `minimize` ou `quit`.
    pub close_action: String,
    /// Aparência do RGB do PC e se ela volta ao abrir o app.
    pub rgb: crate::modules::rgb::Saved,
    /// Função dos botões gravada no mouse, que não deixa ler de volta.
    pub mouse_buttons: Option<crate::modules::mouse::Buttons>,
    /// Exibe o módulo GitHub no menu lateral.
    pub show_github: bool,
    /// Exibe o módulo Docker no menu lateral.
    pub show_docker: bool,
    /// Exibe o módulo Máquinas virtuais no menu lateral (apenas Linux).
    pub show_vms: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchConfig {
    pub enabled: bool,
    pub prs: bool,
    pub issues: bool,
    /// Avisa quando um workflow do GitHub Actions falha.
    pub ci: bool,
    /// Intervalo entre verificações, em minutos.
    pub minutes: u32,
    /// Projetos observados, como `dono/nome`.
    pub repos: Vec<String>,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            prs: true,
            issues: true,
            ci: true,
            minutes: 5,
            repos: Vec::new(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            accent: "blue".to_string(),
            window: None,
            module: "monitor".to_string(),
            repos_root: "~/development".to_string(),
            rail_expanded: true,
            github_orgs: Vec::new(),
            github_watch: WatchConfig::default(),
            repo_favorites: Vec::new(),
            github_favorites: Vec::new(),
            editor: "code".to_string(),
            monitor_alerts: true,
            alert_cpu: 90.0,
            alert_temp: 85.0,
            alert_disk: 90.0,
            check_updates: true,
            update_notified: String::new(),
            vm_backup_dir: "~/VMs/backup".to_string(),
            system_titlebar: false,
            close_action: "ask".to_string(),
            rgb: Default::default(),
            mouse_buttons: None,
            show_github: true,
            show_docker: true,
            show_vms: true,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let Some(path) = path() else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read(&path) else {
            return Self::default();
        };
        serde_json::from_slice(&raw).unwrap_or_else(|_| {
            // O próximo salvamento troca o arquivo; guarda o original antes.
            let _ = std::fs::copy(&path, path.with_extension("json.bad"));
            Self::default()
        })
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let Some(path) = path() else {
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Grava ao lado e troca: um crash no meio não deixa o JSON truncado.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }
}

fn path() -> Option<PathBuf> {
    let base = directories::BaseDirs::new()?;
    Some(base.data_dir().join("devstation").join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn round_trips_and_fills_missing_fields() {
        let settings = Settings {
            theme: "light".to_string(),
            accent: "green".to_string(),
            window: Some([1100.0, 700.0]),
            module: "docker".to_string(),
            repos_root: "~/dev".to_string(),
            rail_expanded: false,
            github_orgs: vec!["acme".to_string()],
            github_watch: super::WatchConfig::default(),
            repo_favorites: vec!["/tmp/a".to_string()],
            github_favorites: Vec::new(),
            editor: "zed".to_string(),
            monitor_alerts: false,
            alert_cpu: 80.0,
            alert_temp: 75.0,
            alert_disk: 85.0,
            check_updates: false,
            update_notified: "0.2.0".to_string(),
            vm_backup_dir: "/tmp/vms".to_string(),
            system_titlebar: true,
            close_action: "minimize".to_string(),
            rgb: Default::default(),
            mouse_buttons: Some([[1, 0, 0xF0, 0]; 16]),
            show_github: true,
            show_docker: true,
            show_vms: true,
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);

        let partial = serde_json::from_str::<Settings>(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(partial.theme, "dark");
        assert_eq!(partial.module, "monitor");
        assert_eq!(partial.repos_root, "~/development");
        assert!(partial.rail_expanded);
        assert_eq!(partial.window, None);
        assert_eq!(partial.close_action, "ask");
    }
}
