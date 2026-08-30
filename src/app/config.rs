use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey: String,
    pub notifications: bool,
    pub history_limit: usize,
    pub max_recording_seconds: u64,
    pub paste_order: Vec<String>,
    pub input_device_name: Option<String>,
    pub backend: TranscriptionBackend,
    pub parakeet_model_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TranscriptionBackend {
    Whisper,
    Parakeet,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Space".to_string(),
            notifications: true,
            history_limit: 10,
            max_recording_seconds: 300,
            paste_order: vec![
                "Ctrl+Shift+V".to_string(),
                "Ctrl+V".to_string(),
                "Shift+Insert".to_string(),
            ],
            input_device_name: None,
            backend: TranscriptionBackend::Whisper,
            parakeet_model_dir: None,
        }
    }
}

impl AppConfig {
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Self::load(path);
        }

        let config = Self::default();
        config.save(path)?;
        Ok(config)
    }

    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .with_context(|| format!("read config file {}", path.display()))?;
        let config: AppConfig = toml::from_str(&raw)
            .with_context(|| format!("parse config file {}", path.display()))?;
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let raw = toml::to_string_pretty(self).context("serialize config")?;
        fs::write(path, raw).with_context(|| format!("write config file {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn writes_default_when_missing() {
        let temp = tempdir().expect("tempdir");
        let path = temp.path().join("config.toml");

        let loaded = AppConfig::load_or_create(&path).expect("load or create");

        assert_eq!(loaded, AppConfig::default());
        assert!(path.exists());
    }

    #[test]
    fn loads_existing_file() {
        let temp = tempdir().expect("tempdir");
        let path = temp.path().join("config.toml");

        let mut cfg = AppConfig::default();
        cfg.hotkey = "Alt+R".to_string();
        cfg.save(&path).expect("save config");

        let loaded = AppConfig::load_or_create(&path).expect("load config");
        assert_eq!(loaded.hotkey, "Alt+R");
    }
}
