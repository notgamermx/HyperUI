use anyhow::{Context, Result};
use serde::Deserialize;
use std::{fs, path::PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub application: ApplicationSettings,
    pub window: WindowSettings,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ApplicationSettings {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    pub width: f64,
    pub height: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            application: ApplicationSettings::default(),
            window: WindowSettings::default(),
        }
    }
}

impl Default for ApplicationSettings {
    fn default() -> Self {
        Self { name: "HyperUI 2.0".to_owned() }
    }
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self { width: 1100.0, height: 720.0 }
    }
}

pub fn load() -> Result<Settings> {
    let path = config_path();
    if !path.exists() {
        return Ok(Settings::default());
    }

    let contents = fs::read_to_string(&path)
        .with_context(|| format!("Failed to read configuration at {}", path.display()))?;
    toml::from_str(&contents)
        .with_context(|| format!("Invalid configuration at {}", path.display()))
}

fn config_path() -> PathBuf {
    PathBuf::from("config/default.toml")
}
