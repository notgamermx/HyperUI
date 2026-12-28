//! Direct2D + DirectWrite immediate-mode vector and text renderer.

use std::collections::HashMap;

use hyperui_theme::{Point, Rect, Rgba};
use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    Medium,
    SemiBold,
    Bold,
}

impl FontWeight {
    fn to_dwrite(self) -> DWRITE_FONT_WEIGHT {
        match self {
            Self::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            Self::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            Self::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Self::Bold => DWRITE_FONT_WEIGHT_BOLD,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TextKey {
    size_tenths: u32,
    weight: FontWeight,
    align: TextAlign,
    mono: bool,
}

/// Manages Direct2D + DirectWrite factories and per-HWND render target.
pub struct SurfaceRenderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    target: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    text_formats: HashMap<TextKey, IDWriteTextFormat>,
    dpi: f32,
}

impl SurfaceRenderer {
    pub fn new() -> Result<Self> {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self {
            d2d,
            dwrite,
            target: None,
            brush: None,
            text_formats: HashMap::new(),
            dpi: 96.0,
        })
    }

    pub fn ensure_target(
        &mut self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: f32,
    ) -> Result<()> {
        self.dpi = dpi.max(96.0);
        let size = D2D_SIZE_U {
            width: width_px.max(1),
            height: height_px.max(1),
        };

        if let Some(target) = &self.target {
            unsafe {
                target.SetDpi(self.dpi, self.dpi);
                let _ = target.Resize(&size);
            }
            return Ok(());
        }

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: self.dpi,
            dpiY: self.dpi,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: size,
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let target = unsafe { self.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props)? };
        unsafe {
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        let brush = unsafe { target.CreateSolidColorBrush(&to_d2d_color(Rgba::WHITE), None)? };
        self.target = Some(target);
        self.brush = Some(brush);
        Ok(())
    }

    pub fn discard_target(&mut self) {
        self.brush = None;
        self.target = None;
    }

    /// Execute a drawing closure inside `BeginDraw` / `EndDraw`.
    pub fn draw<F>(
        &mut self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        f: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        self.ensure_target(hwnd, width_px, height_px, dpi)?;
        let target = self.target.as_ref().unwrap().clone();
        let brush = self.brush.as_ref().unwrap().clone();

        unsafe {
            target.BeginDraw();
            target.Clear(Some(&to_d2d_color(Rgba::TRANSPARENT)));
        }

        {
            let mut canvas = Canvas {
                target: &target,
                brush: &brush,
                dwrite: &self.dwrite,
                text_formats: &mut self.text_formats,
            };
            f(&mut canvas);
        }

        let end = unsafe { target.EndDraw(None, None) };
        if end.is_err() {
            // Recreate device-dependent resources on device loss.
            self.discard_target();
        }
        end
    }
}

/// Immediate-mode drawing surface passed to UI views.
pub struct Canvas<'a> {
    target: &'a ID2D1HwndRenderTarget,
    brush: &'a ID2D1SolidColorBrush,
    dwrite: &'a IDWriteFactory,
    text_formats: &'a mut HashMap<TextKey, IDWriteTextFormat>,
}

impl<'a> Canvas<'a> {
    fn set_color(&self, color: Rgba) {
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
        }
    }

    pub fn fill_rounded_rect(&self, rect: Rect, radius: f32, color: Rgba) {
        self.set_color(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.target.FillRoundedRectangle(&rr, self.brush);
        }
    }

    pub fn stroke_rounded_rect(&self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        self.set_color(color);
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.target
                .DrawRoundedRectangle(&rr, self.brush, width, None);
        }
    }

    /// Draw a glass card/island with fill, outer subtle border, and inner top specular rim.
    pub fn glass_island(&self, rect: Rect, radius: f32, bg: Rgba, border: Rgba, highlight: Rgba) {
        self.fill_rounded_rect(rect, radius, bg);
        self.stroke_rounded_rect(rect.inset(0.5, 0.5), radius, 1.0, border);
        // Subtle top rim reflection
        let rim = Rect::new(
            rect.x + radius * 0.6,
            rect.y + 1.0,
            (rect.w - radius * 1.2).max(0.0),
            1.0,
        );
        if rim.w > 4.0 {
            self.fill_rounded_rect(rim, 0.5, highlight.with_alpha(highlight.a * 0.45));
        }
    }

    pub fn fill_circle(&self, center: Point, radius: f32, color: Rgba) {
        self.set_color(color);
        let ellipse = D2D1_ELLIPSE {
            point: D2D_POINT_2F {
                x: center.x,
                y: center.y,
            },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.target.FillEllipse(&ellipse, self.brush);
        }
    }

    pub fn draw_line(&self, a: Point, b: Point, width: f32, color: Rgba) {
        self.set_color(color);
        unsafe {
            self.target.DrawLine(
                D2D_POINT_2F { x: a.x, y: a.y },
                D2D_POINT_2F { x: b.x, y: b.y },
                self.brush,
                width,
                None,
            );
        }
    }

    pub fn progress_bar(&self, rect: Rect, fraction: f32, track: Rgba, fill: Rgba) {
        let r = rect.h * 0.5;
        self.fill_rounded_rect(rect, r, track);
        let w = (rect.w * fraction.clamp(0.0, 1.0)).max(if fraction > 0.0 { rect.h } else { 0.0 });
        if w > 0.0 {
            self.fill_rounded_rect(Rect::new(rect.x, rect.y, w.min(rect.w), rect.h), r, fill);
        }
    }

    pub fn draw_text(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Rgba,
    ) {
        self.draw_text_styled(text, rect, size, weight, align, color, false);
    }

    pub fn draw_mono_text(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Rgba,
    ) {
        self.draw_text_styled(text, rect, size, weight, align, color, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text_styled(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        color: Rgba,
        mono: bool,
    ) {
        if text.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let key = TextKey {
            size_tenths: (size * 10.0).round() as u32,
            weight,
            align,
            mono,
        };
        let format = if let Some(fmt) = self.text_formats.get(&key) {
            fmt.clone()
        } else {
            let family = if mono {
                HSTRING::from("Cascadia Mono")
            } else {
                HSTRING::from("Segoe UI Variable Text")
            };
            let locale = HSTRING::from("en-US");
            let created = unsafe {
                self.dwrite.CreateTextFormat(
                    PCWSTR(family.as_ptr()),
                    None,
                    weight.to_dwrite(),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(6.0),
                    PCWSTR(locale.as_ptr()),
                )
            };
            let Ok(fmt) = created else { return };
            unsafe {
                let dwrite_align = match align {
                    TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                    TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                    TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
                };
                let _ = fmt.SetTextAlignment(dwrite_align);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            }
            self.text_formats.insert(key, fmt.clone());
            fmt
        };

        self.set_color(color);
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.target.DrawText(
                &wide,
                &format,
                &to_d2d_rect(rect),
                self.brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

fn to_d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn to_d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
