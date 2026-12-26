//! Typed TOML configuration for HyperUI.

use hyper_shapes::ThemeMode;
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarPosition {
    Top,
    #[default]
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeSetting {
    #[default]
    Auto,
    Dark,
    Light,
}

impl From<ThemeSetting> for ThemeMode {
    fn from(value: ThemeSetting) -> Self {
        match value {
            ThemeSetting::Auto => Self::Auto,
            ThemeSetting::Dark => Self::Dark,
            ThemeSetting::Light => Self::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionStyle {
    #[default]
    Spring,
    Calm,
    Instant,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub application: ApplicationSettings,
    pub bar: BarSettings,
    pub theme: ThemeSettings,
    pub islands: IslandSettings,
    pub motion: MotionSettings,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ApplicationSettings {
    pub name: String,
    /// When true, HyperUI never hides or modifies the Windows taskbar.
    pub safe_try_mode: bool,
}

impl Default for ApplicationSettings {
    fn default() -> Self {
        Self {
            name: "HyperUI".to_owned(),
            safe_try_mode: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct BarSettings {
    pub position: BarPosition,
    pub height: f32,
    pub edge_margin: f32,
    pub island_gap: f32,
    pub corner_radius: f32,
}

impl Default for BarSettings {
    fn default() -> Self {
        Self {
            position: BarPosition::Bottom,
            height: 46.0,
            edge_margin: 12.0,
            island_gap: 10.0,
            corner_radius: 16.0,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ThemeSettings {
    pub mode: ThemeSetting,
    pub wallpaper_adaptive: bool,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            mode: ThemeSetting::Auto,
            wallpaper_adaptive: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct IslandSettings {
    pub show_apps: bool,
    pub show_pill: bool,
    pub show_stats: bool,
    pub show_clock: bool,
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            show_apps: true,
            show_pill: true,
            show_stats: true,
            show_clock: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct MotionSettings {
    pub style: MotionStyle,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            style: MotionStyle::Spring,
        }
    }
}

impl Settings {
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        toml::from_str(&raw)
            .map_err(|err| format!("invalid TOML in {}: {err}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_toml_with_defaults() {
        let parsed: Settings = toml::from_str(
            r#"
            [bar]
            position = "top"
            height = 50.0
            "#,
        )
        .unwrap();
        assert_eq!(parsed.bar.position, BarPosition::Top);
        assert_eq!(parsed.bar.height, 50.0);
        assert!(parsed.islands.show_pill);
        assert!(parsed.application.safe_try_mode);
    }
}
