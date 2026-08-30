use anyhow::{Context, Result};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct BootstrapPaths {
    pub state_dir: PathBuf,
    pub config_file: PathBuf,
    pub history_file: PathBuf,
    pub lock_file: PathBuf,
    pub log_file: PathBuf,
}

pub fn bootstrap() -> Result<BootstrapPaths> {
    let config_base = dirs::config_dir().context("no XDG config directory")?;
    let state_base = dirs::state_dir().context("no XDG state directory")?;

    let config_dir = config_base.join("speech-to-text");
    let state_dir = state_base.join("speech-to-text");

    fs::create_dir_all(&config_dir).with_context(|| format!("create {}", config_dir.display()))?;
    fs::create_dir_all(&state_dir).with_context(|| format!("create {}", state_dir.display()))?;

    Ok(BootstrapPaths {
        state_dir: state_dir.clone(),
        config_file: config_dir.join("config.toml"),
        history_file: state_dir.join("history.json"),
        lock_file: state_dir.join("app.lock"),
        log_file: state_dir.join("app.log"),
    })
}
