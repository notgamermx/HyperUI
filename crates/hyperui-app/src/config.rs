//! Persistent TOML configuration for HyperUI (`%APPDATA%\HyperUI\config.toml`).

use std::path::PathBuf;

use hyperui_theme::{Rgba, SurfaceStyle, ThemeMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarEdge {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentPreset {
    Adaptive,
    Blue,
    Violet,
    Emerald,
    Amber,
    Rose,
    Cyan,
}

impl AccentPreset {
    pub fn next(self) -> Self {
        match self {
            Self::Adaptive => Self::Blue,
            Self::Blue => Self::Violet,
            Self::Violet => Self::Emerald,
            Self::Emerald => Self::Amber,
            Self::Amber => Self::Rose,
            Self::Rose => Self::Cyan,
            Self::Cyan => Self::Adaptive,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Adaptive => "Wallpaper",
            Self::Blue => "Ocean Blue",
            Self::Violet => "Royal Violet",
            Self::Emerald => "Emerald",
            Self::Amber => "Warm Amber",
            Self::Rose => "Coral Rose",
            Self::Cyan => "Electric Cyan",
        }
    }

    pub fn resolve_color(self, wallpaper_accent: Option<Rgba>) -> Rgba {
        match self {
            Self::Adaptive => wallpaper_accent.unwrap_or_else(|| Rgba::from_hex(0x5B9BFF)),
            Self::Blue => Rgba::from_hex(0x5B9BFF),
            Self::Violet => Rgba::from_hex(0xA78BFA),
            Self::Emerald => Rgba::from_hex(0x34D399),
            Self::Amber => Rgba::from_hex(0xFBBF24),
            Self::Rose => Rgba::from_hex(0xFB7185),
            Self::Cyan => Rgba::from_hex(0x22D3EE),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    // General
    pub bar_edge: BarEdge,
    pub auto_hide: bool,
    pub clock_24h: bool,
    pub show_seconds: bool,
    pub focus_minutes: u32,
    pub launch_on_startup: bool,

    // Appearance
    pub theme: ThemeMode,
    pub surface: SurfaceStyle,
    pub accent_preset: AccentPreset,
    pub glass_opacity: u8,
    pub overlay_animations: bool,
    pub dock_magnification: bool,

    // Islands
    pub show_apps_island: bool,
    pub show_switcher_btn: bool,
    pub show_clipboard_btn: bool,
    pub show_media_pill: bool,
    pub show_telemetry: bool,
    pub show_clock_date: bool,

    // Shortcuts
    pub hotkeys_enabled: bool,

    // User data
    pub todos: Vec<TodoItem>,
    pub stash: Vec<String>,
    #[serde(default)]
    pub pinned_taskbar: Vec<String>,
    #[serde(default)]
    pub pinned_start: Vec<String>,
    #[serde(default)]
    pub pins_initialized: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            bar_edge: BarEdge::Bottom,
            auto_hide: false,
            clock_24h: true,
            show_seconds: false,
            focus_minutes: 25,
            launch_on_startup: false,
            theme: ThemeMode::Auto,
            surface: SurfaceStyle::Glass,
            accent_preset: AccentPreset::Adaptive,
            glass_opacity: 80,
            overlay_animations: true,
            dock_magnification: true,
            show_apps_island: true,
            show_switcher_btn: true,
            show_clipboard_btn: true,
            show_media_pill: true,
            show_telemetry: true,
            show_clock_date: true,
            hotkeys_enabled: true,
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
            pinned_taskbar: Vec::new(),
            pinned_start: Vec::new(),
            pins_initialized: false,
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
        assert_eq!(decoded.accent_preset, AccentPreset::Adaptive);
        assert_eq!(decoded.glass_opacity, 80);
        assert_eq!(decoded.focus_minutes, 25);
        assert!(decoded.hotkeys_enabled);
    }

    #[test]
    fn accent_preset_cycles_full_loop() {
        let start = AccentPreset::Adaptive;
        let mut cur = start;
        for _ in 0..7 {
            cur = cur.next();
        }
        assert_eq!(cur, start);
    }
}
