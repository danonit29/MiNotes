use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use minote_core::{MiNoteError, PenConfig, Result, ThemeMode};

use crate::atomic::atomic_write_bytes;

use super::MiNoteWorkspace;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub pen: PenConfig,
    pub pdf_backend: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            pen: PenConfig::default(),
            pdf_backend: "Auto".to_string(),
        }
    }
}

impl MiNoteWorkspace {
    #[must_use]
    pub fn settings_path(&self) -> PathBuf {
        self.root_dir.join("settings.toml")
    }

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(parsed) = toml::from_str::<AppSettings>(&raw)
        {
            return parsed;
        }
        AppSettings::default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let toml_str =
            toml::to_string_pretty(settings).map_err(|e| MiNoteError::Serde(e.to_string()))?;
        atomic_write_bytes(&self.settings_path(), toml_str.as_bytes())
    }
}
