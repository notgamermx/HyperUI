//! Original color system, wallpaper accent extraction, design tokens, and geometry for HyperUI.

use serde::{Deserialize, Serialize};

/// Linear-friendly RGBA color in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: (r as f32) / 255.0,
            g: (g as f32) / 255.0,
            b: (b as f32) / 255.0,
            a: (a as f32) / 255.0,
        }
    }

    pub fn from_hex(hex: u32) -> Self {
        let r = ((hex >> 16) & 0xFF) as u8;
        let g = ((hex >> 8) & 0xFF) as u8;
        let b = (hex & 0xFF) as u8;
        Self::from_u8(r, g, b, 255)
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            ..self
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    /// Relative perceptual luminance (WCAG 2.1).
    pub fn luminance(self) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    /// WCAG contrast ratio between two opaque colors.
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.luminance();
        let l2 = other.luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Pack into Win32 `COLORREF` (`0x00BBGGRR`).
    pub fn to_colorref(self) -> u32 {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        r | (g << 8) | (b << 16)
    }

    /// Pack into `0xAARRGGBB` for composition / DWM APIs.
    pub fn to_argb_u32(self) -> u32 {
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u32;
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }
}

/// Extract a vivid, balanced accent color from a tightly-packed RGB24 image buffer.
pub fn extract_accent_from_rgb(rgb: &[u8]) -> Rgba {
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut total_w = 0.0f64;

    for chunk in rgb.as_chunks::<3>().0 {
        let r = (chunk[0] as f64) / 255.0;
        let g = (chunk[1] as f64) / 255.0;
        let b = (chunk[2] as f64) / 255.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = if max_c > 0.001 {
            (max_c - min_c) / max_c
        } else {
            0.0
        };
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        // Prefer saturated mid-tones so dark shadows and blown highlights don't dominate.
        let midtone_bias = 1.0 - (luma - 0.5).abs() * 1.4;
        let w = (sat * sat + 0.05) * midtone_bias.max(0.08);
        sum_r += r * w;
        sum_g += g * w;
        sum_b += b * w;
        total_w += w;
    }

    if total_w <= 1e-6 {
        return Rgba::from_hex(0x4F8EF7);
    }

    Rgba::new(
        (sum_r / total_w) as f32,
        (sum_g / total_w) as f32,
        (sum_b / total_w) as f32,
        1.0,
    )
}

/// Ensure an accent color is vivid and legible (never muddy dark grey on dark wallpapers).
pub fn ensure_vivid_accent(c: Rgba, is_dark: bool) -> Rgba {
    let max_c = c.r.max(c.g).max(c.b);
    let min_c = c.r.min(c.g).min(c.b);
    let delta = max_c - min_c;
    let sat = if max_c > 1e-4 { delta / max_c } else { 0.0 };

    // If the extracted wallpaper color is nearly grey/achromatic, fall back to a crisp sky blue.
    if sat < 0.14 || max_c < 0.08 {
        return if is_dark {
            Rgba::from_hex(0x60A5FA)
        } else {
            Rgba::from_hex(0x2563EB)
        };
    }

    // Convert RGB -> HSV so we can clamp saturation and value into a vibrant, legible range.
    let hue = if delta < 1e-5 {
        0.0
    } else if (max_c - c.r).abs() < 1e-5 {
        60.0 * (((c.g - c.b) / delta).rem_euclid(6.0))
    } else if (max_c - c.g).abs() < 1e-5 {
        60.0 * (((c.b - c.r) / delta) + 2.0)
    } else {
        60.0 * (((c.r - c.g) / delta) + 4.0)
    };

    let target_s = if is_dark {
        sat.clamp(0.55, 0.85)
    } else {
        sat.clamp(0.62, 0.90)
    };
    let target_v = if is_dark {
        max_c.clamp(0.86, 0.98)
    } else {
        max_c.clamp(0.52, 0.72)
    };

    hsv_to_rgba(hue, target_s, target_v, 1.0)
}

fn hsv_to_rgba(h: f32, s: f32, v: f32, a: f32) -> Rgba {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgba::new(r1 + m, g1 + m, b1 + m, a)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceStyle {
    Glass,
    Tonal,
}

/// Complete semantic color palette for HyperUI surfaces and controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub style: SurfaceStyle,
    pub surface_bg: Rgba,
    pub surface_elevated: Rgba,
    pub surface_hover: Rgba,
    pub surface_active: Rgba,
    pub border: Rgba,
    pub border_highlight: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
    pub shadow: Rgba,
}

impl ThemePalette {
    pub fn build(
        mode: ThemeMode,
        style: SurfaceStyle,
        system_dark: bool,
        accent: Option<Rgba>,
    ) -> Self {
        let is_dark = match mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::Auto => system_dark,
        };
        let raw_accent = accent.unwrap_or_else(|| Rgba::from_hex(0x5B9BFF));
        let accent = ensure_vivid_accent(raw_accent, is_dark);

        if is_dark {
            let base = match style {
                SurfaceStyle::Glass => Rgba::from_hex(0x10131A).mix(accent, 0.08).with_alpha(0.76),
                SurfaceStyle::Tonal => Rgba::from_hex(0x161922).mix(accent, 0.14).with_alpha(0.94),
            };
            Self {
                is_dark: true,
                style,
                surface_bg: base,
                surface_elevated: Rgba::from_hex(0x1D2230).mix(accent, 0.10).with_alpha(0.88),
                surface_hover: Rgba::WHITE.with_alpha(0.11),
                surface_active: accent.with_alpha(0.28),
                border: Rgba::WHITE.with_alpha(0.14),
                border_highlight: Rgba::WHITE.with_alpha(0.26),
                text_primary: Rgba::from_hex(0xF5F7FA),
                text_secondary: Rgba::from_hex(0xB8C0D0),
                text_muted: Rgba::from_hex(0x7E8799),
                accent,
                accent_soft: accent.with_alpha(0.22),
                success: Rgba::from_hex(0x4ADE80),
                warning: Rgba::from_hex(0xFBBF24),
                danger: Rgba::from_hex(0xF87171),
                shadow: Rgba::BLACK.with_alpha(0.45),
            }
        } else {
            let base = match style {
                SurfaceStyle::Glass => Rgba::from_hex(0xF4F6FA).mix(accent, 0.06).with_alpha(0.78),
                SurfaceStyle::Tonal => Rgba::from_hex(0xECEFF6).mix(accent, 0.10).with_alpha(0.95),
            };
            Self {
                is_dark: false,
                style,
                surface_bg: base,
                surface_elevated: Rgba::WHITE.with_alpha(0.92),
                surface_hover: Rgba::BLACK.with_alpha(0.07),
                surface_active: accent.with_alpha(0.20),
                border: Rgba::BLACK.with_alpha(0.10),
                border_highlight: Rgba::WHITE.with_alpha(0.80),
                text_primary: Rgba::from_hex(0x111520),
                text_secondary: Rgba::from_hex(0x475063),
                text_muted: Rgba::from_hex(0x788296),
                accent,
                accent_soft: accent.with_alpha(0.16),
                success: Rgba::from_hex(0x16A34A),
                warning: Rgba::from_hex(0xD97706),
                danger: Rgba::from_hex(0xDC2626),
                shadow: Rgba::BLACK.with_alpha(0.18),
            }
        }
    }
}

/// 2D point in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// 2D size in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

impl Size {
    pub const fn new(w: f32, h: f32) -> Self {
        Self { w, h }
    }
}

/// Axis-aligned rectangle in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center(self) -> Point {
        Point::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }

    pub fn inset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - dx * 2.0).max(0.0),
            h: (self.h - dy * 2.0).max(0.0),
        }
    }

    pub fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: self.w,
            h: self.h,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_palettes_have_legible_contrast() {
        let dark = ThemePalette::build(ThemeMode::Dark, SurfaceStyle::Tonal, true, None);
        assert!(dark.text_primary.contrast_ratio(dark.surface_bg) > 7.0);

        let light = ThemePalette::build(ThemeMode::Light, SurfaceStyle::Tonal, false, None);
        assert!(light.text_primary.contrast_ratio(light.surface_bg) > 7.0);
    }

    #[test]
    fn accent_extraction_prefers_saturated_color() {
        // 3 grey pixels + 1 vivid blue pixel
        let pixels = [30, 30, 30, 20, 20, 20, 40, 40, 40, 20, 120, 240];
        let accent = extract_accent_from_rgb(&pixels);
        assert!(accent.b > accent.r);
    }

    #[test]
    fn rect_contains_and_inset() {
        let r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert!(r.contains(Point::new(50.0, 40.0)));
        assert!(!r.contains(Point::new(5.0, 40.0)));
        let inner = r.inset(5.0, 5.0);
        assert_eq!(inner, Rect::new(15.0, 25.0, 90.0, 40.0));
    }
}
