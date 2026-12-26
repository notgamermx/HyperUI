//! Pure-Rust premultiplied BGRA canvas with anti-aliased SDF glass primitives.

use crate::font;
use hyper_shapes::{GlassPalette, Rect, Rgba};

/// A 32-bit premultiplied BGRA surface compatible with Win32 `UpdateLayeredWindow`.
pub struct GlassCanvas {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

impl GlassCanvas {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            pixels: vec![0; (w as usize) * (h as usize)],
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            self.pixels.resize((w as usize) * (h as usize), 0);
        }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    fn blend_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = (y as usize) * (self.width as usize) + (x as usize);
        self.pixels[idx] = color.blend_over_premultiplied(self.pixels[idx]);
    }

    /// Draw an anti-aliased rounded rectangle filled with `color`.
    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if rect.width <= 0.0 || rect.height <= 0.0 || color.a <= 0.0 {
            return;
        }
        let r = radius.min(rect.width * 0.5).min(rect.height * 0.5).max(0.0);
        let min_x = (rect.x.floor() as i32 - 1).max(0);
        let min_y = (rect.y.floor() as i32 - 1).max(0);
        let max_x = (rect.right().ceil() as i32 + 1).min(self.width as i32 - 1);
        let max_y = (rect.bottom().ceil() as i32 + 1).min(self.height as i32 - 1);

        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let half_w = rect.width * 0.5 - r;
        let half_h = rect.height * 0.5 - r;

        for py in min_y..=max_y {
            let dy = (py as f32 + 0.5 - cy).abs() - half_h;
            for px in min_x..=max_x {
                let dx = (px as f32 + 0.5 - cx).abs() - half_w;
                let dist = rounded_box_sdf(dx, dy, r);
                let coverage = (0.5 - dist).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    self.blend_pixel(px, py, color.with_alpha(color.a * coverage));
                }
            }
        }
    }

    /// Draw a Smooth-style glass island: soft drop shadow, vertical sheen body,
    /// and a crisp 1px specular rim.
    pub fn draw_glass_surface(
        &mut self,
        rect: Rect,
        radius: f32,
        palette: &GlassPalette,
        elevated: bool,
    ) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let r = radius.min(rect.width * 0.5).min(rect.height * 0.5).max(0.0);

        // Soft layered shadow slightly offset downward.
        let shadow_pad = 10.0_f32;
        let min_x = ((rect.x - shadow_pad).floor() as i32).max(0);
        let min_y = ((rect.y - shadow_pad).floor() as i32).max(0);
        let max_x = ((rect.right() + shadow_pad).ceil() as i32).min(self.width as i32 - 1);
        let max_y =
            ((rect.bottom() + shadow_pad + 4.0).ceil() as i32).min(self.height as i32 - 1);

        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let half_w = rect.width * 0.5 - r;
        let half_h = rect.height * 0.5 - r;

        let base_surface = if elevated {
            palette.surface_elevated
        } else {
            palette.surface
        };

        for py in min_y..=max_y {
            let y_f = py as f32 + 0.5;
            let v_t = ((y_f - rect.y) / rect.height).clamp(0.0, 1.0);
            let dy_body = (y_f - cy).abs() - half_h;
            let dy_shadow = (y_f - (cy + 3.0)).abs() - half_h;

            for px in min_x..=max_x {
                let x_f = px as f32 + 0.5;
                let dx = (x_f - cx).abs() - half_w;

                // Drop shadow outside the body.
                let shadow_dist = rounded_box_sdf(dx, dy_shadow, r);
                if shadow_dist > -1.0 && shadow_dist < shadow_pad {
                    let falloff = (1.0 - (shadow_dist.max(0.0) / shadow_pad)).powi(2);
                    let shadow_a = palette.shadow.a * falloff * 0.55;
                    if shadow_a > 0.002 {
                        self.blend_pixel(px, py, palette.shadow.with_alpha(shadow_a));
                    }
                }

                // Glass body + subtle top specular sheen + 1px rim.
                let dist = rounded_box_sdf(dx, dy_body, r);
                let body_cov = (0.5 - dist).clamp(0.0, 1.0);
                if body_cov > 0.0 {
                    let sheen = (1.0 - v_t) * 0.06;
                    let fill = Rgba::new(
                        (base_surface.r + sheen).min(1.0),
                        (base_surface.g + sheen).min(1.0),
                        (base_surface.b + sheen).min(1.0),
                        base_surface.a * body_cov,
                    );
                    self.blend_pixel(px, py, fill);

                    // 1.2px inner specular rim, strongest along the top edge.
                    if dist > -1.4 {
                        let rim_band = (1.0 - (dist + 0.6).abs() / 0.9).clamp(0.0, 1.0);
                        let top_boost = 1.0 + (1.0 - v_t) * 0.45;
                        let rim_a = (palette.rim.a * rim_band * top_boost * body_cov).min(1.0);
                        if rim_a > 0.002 {
                            self.blend_pixel(px, py, palette.rim.with_alpha(rim_a));
                        }
                    }
                }
            }
        }
    }

    /// Measure the pixel width of `text` at integer `scale`.
    pub fn measure_text(text: &str, scale: u32) -> f32 {
        let s = scale.max(1) as f32;
        let count = text.chars().count();
        if count == 0 {
            0.0
        } else {
            (count as f32 * 6.0 - 1.0) * s
        }
    }

    /// Draw crisp bitmap text at `(x, y)` with integer `scale`.
    pub fn draw_text(&mut self, text: &str, x: f32, y: f32, scale: u32, color: Rgba) {
        let s = scale.max(1) as i32;
        let mut cursor_x = x.round() as i32;
        let base_y = y.round() as i32;

        for ch in text.chars() {
            let rows = font::glyph(ch);
            for (row_idx, bits) in rows.iter().enumerate() {
                for col in 0..5 {
                    if (bits & (1 << (4 - col))) != 0 {
                        let px = cursor_x + col * s;
                        let py = base_y + (row_idx as i32) * s;
                        for sy in 0..s {
                            for sx in 0..s {
                                self.blend_pixel(px + sx, py + sy, color);
                            }
                        }
                    }
                }
            }
            cursor_x += 6 * s;
        }
    }
}

fn rounded_box_sdf(dx: f32, dy: f32, radius: f32) -> f32 {
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - radius
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper_shapes::ThemeMode;

    #[test]
    fn glass_surface_draws_opaque_pixels_inside_and_transparent_outside() {
        let mut canvas = GlassCanvas::new(160, 80);
        let palette = GlassPalette::from_seed(ThemeMode::Dark, None);
        canvas.draw_glass_surface(Rect::new(20.0, 20.0, 100.0, 40.0), 14.0, &palette, false);

        // Far corner remains transparent.
        assert_eq!(canvas.pixels()[0], 0);
        // Center pixel has non-zero alpha.
        let center_idx = 40 * 160 + 70;
        let alpha = (canvas.pixels()[center_idx] >> 24) & 0xFF;
        assert!(alpha > 150);
    }
}
