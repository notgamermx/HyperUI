//! RGBA color representation and blending utilities.

/// An sRGB color with linear-friendly floating-point channels in `[0.0, 1.0]`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: f32::from(a) / 255.0,
        }
    }

    pub fn from_rgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self::from_u8(r, g, b, 255)
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    pub fn clamped(self) -> Self {
        Self {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a.clamp(0.0, 1.0),
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    /// Relative perceptual luminance in `[0.0, 1.0]`.
    pub fn luminance(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// Convert to premultiplied 32-bit BGRA (`0xAARRGGBB` in little-endian `u32`),
    /// matching Win32 `UpdateLayeredWindow` / `BI_RGB` 32bpp DIB layout.
    pub fn to_premultiplied_bgra(self) -> u32 {
        let c = self.clamped();
        let a = (c.a * 255.0).round() as u32;
        let r = (c.r * c.a * 255.0).round() as u32;
        let g = (c.g * c.a * 255.0).round() as u32;
        let b = (c.b * c.a * 255.0).round() as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }

    /// Porter-Duff `source-over` compositing onto a premultiplied BGRA pixel.
    pub fn blend_over_premultiplied(self, dst: u32) -> u32 {
        let c = self.clamped();
        let sa = c.a;
        if sa <= 0.0 {
            return dst;
        }
        if sa >= 1.0 {
            return c.to_premultiplied_bgra();
        }

        let da = ((dst >> 24) & 0xFF) as f32 / 255.0;
        let dr = ((dst >> 16) & 0xFF) as f32 / 255.0;
        let dg = ((dst >> 8) & 0xFF) as f32 / 255.0;
        let db = (dst & 0xFF) as f32 / 255.0;

        let inv_sa = 1.0 - sa;
        let out_a = (sa + da * inv_sa).clamp(0.0, 1.0);
        let out_r = (c.r * sa + dr * inv_sa).clamp(0.0, 1.0);
        let out_g = (c.g * sa + dg * inv_sa).clamp(0.0, 1.0);
        let out_b = (c.b * sa + db * inv_sa).clamp(0.0, 1.0);

        let a = (out_a * 255.0).round() as u32;
        let r = (out_r * 255.0).round() as u32;
        let g = (out_g * 255.0).round() as u32;
        let b = (out_b * 255.0).round() as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_bgra_packs_channels_correctly() {
        let half_white = Rgba::new(1.0, 1.0, 1.0, 0.5).to_premultiplied_bgra();
        assert_eq!(half_white, 0x8080_8080);

        let solid_red = Rgba::new(1.0, 0.0, 0.0, 1.0).to_premultiplied_bgra();
        assert_eq!(solid_red, 0xFFFF_0000);
    }

    #[test]
    fn blend_over_transparent_matches_premultiplied() {
        let color = Rgba::new(0.2, 0.6, 0.9, 0.75);
        assert_eq!(color.blend_over_premultiplied(0), color.to_premultiplied_bgra());
    }
}
