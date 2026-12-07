use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Preferências que sobrevivem ao fechamento do app. Tudo é opcional: sem
/// arquivo (ou com JSON inválido) o app abre com os valores padrão.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `system`, `light` ou `dark`.
    pub theme: String,
    /// Largura e altura em pontos, como o egui informa.
    pub window: Option<[f32; 2]>,
    /// Chave do módulo aberto por último.
    pub module: String,
    /// Pasta varrida pelo gerenciador de repositórios.
    pub repos_root: String,
    /// Rail da esquerda mostrando os nomes dos módulos.
    pub rail_expanded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            window: None,
            module: "monitor".to_string(),
            repos_root: "~/development".to_string(),
            rail_expanded: true,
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
        serde_json::from_slice(&raw).unwrap_or_default()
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
            window: Some([1100.0, 700.0]),
            module: "docker".to_string(),
            repos_root: "~/dev".to_string(),
            rail_expanded: false,
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);

        let partial = serde_json::from_str::<Settings>(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(partial.theme, "dark");
        assert_eq!(partial.module, "monitor");
        assert_eq!(partial.repos_root, "~/development");
        assert!(partial.rail_expanded);
        assert_eq!(partial.window, None);
    }
}
