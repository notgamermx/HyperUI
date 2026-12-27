//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    Some(vivid(c))
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Glass tint, top and bottom.
    pub tint: (Color, Color),
    /// The opaque fallback when Windows' transparency effects are off.
    pub solid: Color,
    pub rim: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Palette {
    pub fn new(dark: bool, accent: Color, strength: f32) -> Self {
        Self::styled(dark, accent, strength, false)
    }
    /// Build a palette in either the Caelestia-inspired tonal surface style (`glassy = false`)
    /// or the frosted liquid-glass style (`glassy = true`).
    pub fn styled(dark: bool, accent: Color, strength: f32, glassy: bool) -> Self {
        let (h, _, _) = accent.hsl();
        let strength = strength.clamp(0.3, 0.95);
        let on_accent = if accent.contrast(rgb(0x101014)) >= accent.contrast(Color::WHITE) { rgb(0x101014) } else { Color::WHITE };
        if dark {
            if glassy {
                let eff = (strength * 0.72).clamp(0.26, 0.72);
                let base = Color::from_hsl(h, 0.18, 0.105);
                let deep = Color::from_hsl(h, 0.22, 0.055);
                Self {
                    dark,
                    text: rgb(0xf7f8fc),
                    dim: Color::WHITE.alpha(0.70),
                    faint: Color::WHITE.alpha(0.45),
                    card: Color::WHITE.alpha(0.085),
                    track: Color::WHITE.alpha(0.14),
                    well: Color::WHITE.alpha(0.075),
                    raised: Color::WHITE.alpha(0.22),
                    glow: Color::WHITE.alpha(0.09),
                    line: Color::WHITE.alpha(0.12),
                    accent,
                    on_accent,
                    tint: (base.alpha(eff), deep.alpha((eff + 0.10).min(0.86))),
                    solid: Color::from_hsl(h, 0.12, 0.095),
                    rim: Color::WHITE.alpha(0.32),
                    good: rgb(0x4ade80),
                    warn: rgb(0xfbbf24),
                    bad: rgb(0xf87171),
                }
            } else {
                // Caelestia-inspired Material You tonal dark containers.
                let eff = (strength * 0.45 + 0.50).clamp(0.76, 0.96);
                let base = Color::from_hsl(h, 0.24, 0.092);
                let deep = Color::from_hsl(h, 0.28, 0.068);
                Self {
                    dark,
                    text: Color::from_hsl(h, 0.12, 0.96),
                    dim: Color::from_hsl(h, 0.16, 0.80).alpha(0.76),
                    faint: Color::from_hsl(h, 0.14, 0.68).alpha(0.50),
                    card: Color::from_hsl(h, 0.22, 0.165).alpha(0.78),
                    track: Color::from_hsl(h, 0.20, 0.24).alpha(0.62),
                    well: Color::from_hsl(h, 0.24, 0.125).alpha(0.82),
                    raised: accent.mix(Color::from_hsl(h, 0.24, 0.24), 0.72).alpha(0.94),
                    glow: accent.alpha(0.13),
                    line: accent.mix(Color::WHITE, 0.55).alpha(0.12),
                    accent,
                    on_accent,
                    tint: (base.alpha(eff), deep.alpha((eff + 0.05).min(0.98))),
                    solid: Color::from_hsl(h, 0.22, 0.088),
                    rim: accent.mix(Color::WHITE, 0.35).alpha(0.28),
                    good: rgb(0x6ee7b7),
                    warn: rgb(0xfcd34d),
                    bad: rgb(0xfca5a5),
                }
            }
        } else {
            let mut accent = accent;
            while accent.contrast(Color::WHITE) < 4.5 {
                accent = accent.mix(Color::BLACK, 0.06);
            }
            if glassy {
                let eff = (1.0 - (1.0 - strength) * 0.80).clamp(0.44, 0.84);
                let base = Color::from_hsl(h, 0.26, 0.98);
                Self {
                    dark,
                    text: rgb(0x14151a),
                    dim: Color::BLACK.alpha(0.62),
                    faint: Color::BLACK.alpha(0.44),
                    card: Color::WHITE.alpha(0.52),
                    track: Color::BLACK.alpha(0.08),
                    well: Color::BLACK.alpha(0.055),
                    raised: Color::WHITE.alpha(0.92),
                    glow: Color::BLACK.alpha(0.055),
                    line: Color::BLACK.alpha(0.09),
                    accent,
                    on_accent: Color::WHITE,
                    tint: (base.alpha(eff), base.mix(Color::from_hsl(h, 0.32, 0.92), 0.55).alpha((eff + 0.08).min(0.92))),
                    solid: Color::from_hsl(h, 0.16, 0.95),
                    rim: Color::WHITE.alpha(0.88),
                    good: rgb(0x16a34a),
                    warn: rgb(0xb45309),
                    bad: rgb(0xdc2626),
                }
            } else {
                // Caelestia-inspired Material You tonal light containers.
                let eff = (strength * 0.38 + 0.58).clamp(0.84, 0.97);
                let base = Color::from_hsl(h, 0.34, 0.96);
                Self {
                    dark,
                    text: Color::from_hsl(h, 0.18, 0.12),
                    dim: Color::from_hsl(h, 0.16, 0.26).alpha(0.72),
                    faint: Color::from_hsl(h, 0.14, 0.32).alpha(0.52),
                    card: Color::WHITE.alpha(0.72),
                    track: Color::from_hsl(h, 0.22, 0.84).alpha(0.68),
                    well: Color::from_hsl(h, 0.26, 0.88).alpha(0.75),
                    raised: accent.mix(Color::WHITE, 0.82).alpha(0.95),
                    glow: accent.alpha(0.11),
                    line: accent.mix(Color::BLACK, 0.35).alpha(0.10),
                    accent,
                    on_accent: Color::WHITE,
                    tint: (base.alpha(eff), base.mix(Color::from_hsl(h, 0.38, 0.90), 0.65).alpha((eff + 0.04).min(0.98))),
                    solid: Color::from_hsl(h, 0.24, 0.95),
                    rim: accent.mix(Color::WHITE, 0.45).alpha(0.58),
                    good: rgb(0x16a34a),
                    warn: rgb(0xb45309),
                    bad: rgb(0xdc2626),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7);
                assert!(p.text.contrast(p.solid) > 7.0);
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
}
