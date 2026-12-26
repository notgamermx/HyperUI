//! Wallpaper-adaptive glass palettes for dark and light themes.

use crate::Rgba;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    Auto,
}

/// Color tokens for a floating glass island surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassPalette {
    /// Main translucent glass body tint.
    pub surface: Rgba,
    /// Slightly lifted surface when hovered or expanded.
    pub surface_elevated: Rgba,
    /// Specular rim stroke around each glass island.
    pub rim: Rgba,
    /// Soft drop shadow beneath islands.
    pub shadow: Rgba,
    /// Primary foreground text and icons.
    pub text_primary: Rgba,
    /// Muted secondary metadata text.
    pub text_secondary: Rgba,
    /// Accent color derived from the desktop wallpaper.
    pub accent: Rgba,
    /// Warm amber indicator for apps requesting attention.
    pub attention: Rgba,
    /// Subtle pill / active item fill.
    pub chip_fill: Rgba,
}

impl GlassPalette {
    /// Derive a cohesive glass palette from an optional wallpaper seed color.
    ///
    /// When `mode` is [`ThemeMode::Auto`], bright wallpapers select the light glass
    /// theme and darker wallpapers select the dark glass theme.
    pub fn from_seed(mode: ThemeMode, wallpaper_seed: Option<Rgba>) -> Self {
        let seed = wallpaper_seed.unwrap_or(Rgba::from_rgb_u8(74, 138, 224));
        let resolved_light = match mode {
            ThemeMode::Light => true,
            ThemeMode::Dark => false,
            ThemeMode::Auto => seed.luminance() > 0.58,
        };

        if resolved_light {
            let base = Rgba::from_rgb_u8(244, 246, 250).lerp(seed, 0.14);
            Self {
                surface: base.with_alpha(0.78),
                surface_elevated: base.lerp(Rgba::WHITE, 0.25).with_alpha(0.88),
                rim: Rgba::WHITE.with_alpha(0.65),
                shadow: Rgba::new(0.05, 0.07, 0.12, 0.22),
                text_primary: Rgba::from_u8(20, 24, 31, 245),
                text_secondary: Rgba::from_u8(70, 78, 92, 210),
                accent: seed.lerp(Rgba::from_rgb_u8(24, 102, 214), 0.35).with_alpha(1.0),
                attention: Rgba::from_u8(217, 119, 6, 255),
                chip_fill: Rgba::from_u8(15, 23, 42, 22),
            }
        } else {
            let base = Rgba::from_rgb_u8(18, 20, 26).lerp(seed, 0.18);
            Self {
                surface: base.with_alpha(0.76),
                surface_elevated: base.lerp(Rgba::WHITE, 0.10).with_alpha(0.86),
                rim: Rgba::WHITE.with_alpha(0.18),
                shadow: Rgba::new(0.0, 0.0, 0.0, 0.44),
                text_primary: Rgba::from_u8(244, 247, 252, 248),
                text_secondary: Rgba::from_u8(176, 185, 202, 205),
                accent: seed.lerp(Rgba::from_rgb_u8(96, 165, 250), 0.30).with_alpha(1.0),
                attention: Rgba::from_u8(245, 158, 11, 255),
                chip_fill: Rgba::from_u8(255, 255, 255, 26),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_mode_switches_based_on_wallpaper_luminance() {
        let dark = GlassPalette::from_seed(ThemeMode::Auto, Some(Rgba::from_rgb_u8(12, 18, 30)));
        let light = GlassPalette::from_seed(ThemeMode::Auto, Some(Rgba::from_rgb_u8(230, 235, 240)));

        assert!(dark.text_primary.luminance() > 0.8);
        assert!(light.text_primary.luminance() < 0.2);
    }
}
