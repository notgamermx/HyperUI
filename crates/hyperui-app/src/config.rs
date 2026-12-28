//! Persistent TOML configuration for HyperUI (`%APPDATA%\HyperUI\config.toml`).

use std::path::PathBuf;

use hyperui_theme::{SurfaceStyle, ThemeMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarEdge {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub surface: SurfaceStyle,
    pub bar_edge: BarEdge,
    pub auto_hide: bool,
    pub show_telemetry: bool,
    pub show_media_pill: bool,
    pub focus_minutes: u32,
    pub todos: Vec<TodoItem>,
    pub stash: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Auto,
            surface: SurfaceStyle::Glass,
            bar_edge: BarEdge::Bottom,
            auto_hide: false,
            show_telemetry: true,
            show_media_pill: true,
            focus_minutes: 25,
            todos: vec![
                TodoItem {
                    text: "Try clicking the central pill to open Home".to_string(),
                    done: false,
                },
                TodoItem {
                    text: "Open Start or Quick Settings from the bar".to_string(),
                    done: false,
                },
            ],
            stash: vec!["Quick notes & snippets live here".to_string()],
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        base.join("HyperUI").join("config.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(serialized) = toml::to_string_pretty(self) {
            let _ = std::fs::write(&path, serialized);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_toml() {
        let cfg = AppConfig::default();
        let text = toml::to_string_pretty(&cfg).expect("serialize");
        let decoded: AppConfig = toml::from_str(&text).expect("deserialize");
        assert_eq!(decoded.theme, cfg.theme);
        assert_eq!(decoded.surface, cfg.surface);
        assert_eq!(decoded.bar_edge, cfg.bar_edge);
        assert_eq!(decoded.focus_minutes, 25);
    }
}
