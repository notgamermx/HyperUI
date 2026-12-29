//! Direct2D + DirectWrite immediate-mode vector and text renderer.

use std::collections::HashMap;

use hyperui_theme::{Point, Rect, Rgba};
use windows::core::{Result, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_END_CLOSED, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1LinearGradientBrush,
    ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
    HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, UpdateLayeredWindow, ULW_ALPHA};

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

struct LayerSurface {
    width: u32,
    height: u32,
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
}

impl LayerSurface {
    fn create(width: u32, height: u32) -> Result<Self> {
        let w = width.max(1);
        let h = height.max(1);
        unsafe {
            let mem_dc = CreateCompatibleDC(HDC::default());
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // Top-down premultiplied BGRA32 DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old_obj = SelectObject(mem_dc, bitmap);
            Ok(Self {
                width: w,
                height: h,
                mem_dc,
                bitmap,
                old_obj,
            })
        }
    }
}

impl Drop for LayerSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.is_invalid() {
                let _ = SelectObject(self.mem_dc, self.old_obj);
                let _ = DeleteObject(self.bitmap);
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

/// Manages Direct2D + DirectWrite factories and per-pixel alpha layered surface.
pub struct SurfaceRenderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    round_stroke: ID2D1StrokeStyle,
    target: Option<ID2D1DCRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    layer: Option<LayerSurface>,
    text_formats: HashMap<TextKey, IDWriteTextFormat>,
    bitmaps: HashMap<u64, ID2D1Bitmap>,
    dpi: f32,
}

impl SurfaceRenderer {
    pub fn new() -> Result<Self> {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        let round_stroke = unsafe { d2d.CreateStrokeStyle(&stroke_props, None)? };
        Ok(Self {
            d2d,
            dwrite,
            round_stroke,
            target: None,
            brush: None,
            layer: None,
            text_formats: HashMap::new(),
            bitmaps: HashMap::new(),
            dpi: 96.0,
        })
    }

    pub fn ensure_target(&mut self, width_px: u32, height_px: u32, dpi: f32) -> Result<()> {
        self.dpi = dpi.max(96.0);
        let w = width_px.max(1);
        let h = height_px.max(1);

        let need_new_layer = match &self.layer {
            Some(l) => l.width != w || l.height != h,
            None => true,
        };
        if need_new_layer {
            self.layer = Some(LayerSurface::create(w, h)?);
        }

        if let Some(target) = &self.target {
            unsafe {
                target.SetDpi(self.dpi, self.dpi);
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
        let target = unsafe { self.d2d.CreateDCRenderTarget(&rt_props)? };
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
        self.bitmaps.clear();
        self.brush = None;
        self.target = None;
        self.layer = None;
    }

    /// Execute a drawing closure into the premultiplied BGRA DIB and atomically position,
    /// resize, and present via `UpdateLayeredWindow` (zero resize stretch/flicker).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_at<F>(
        &mut self,
        hwnd: HWND,
        dst_x: i32,
        dst_y: i32,
        width_px: u32,
        height_px: u32,
        dpi: f32,
        f: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut Canvas<'_>),
    {
        self.ensure_target(width_px, height_px, dpi)?;
        let target = self.target.as_ref().unwrap().clone();
        let brush = self.brush.as_ref().unwrap().clone();
        let round_stroke = self.round_stroke.clone();
        let layer = self.layer.as_ref().unwrap();
        let w = layer.width as i32;
        let h = layer.height as i32;
        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };

        unsafe {
            target.BindDC(layer.mem_dc, &bind_rect)?;
            target.BeginDraw();
            target.Clear(Some(&to_d2d_color(Rgba::TRANSPARENT)));
        }

        {
            let mut canvas = Canvas {
                d2d: &self.d2d,
                target: &target,
                brush: &brush,
                round_stroke: &round_stroke,
                dwrite: &self.dwrite,
                text_formats: &mut self.text_formats,
                bitmaps: &mut self.bitmaps,
            };
            f(&mut canvas);
        }

        let end = unsafe { target.EndDraw(None, None) };
        if end.is_err() {
            self.discard_target();
            return end;
        }

        unsafe {
            let dst_pt = POINT { x: dst_x, y: dst_y };
            let size = SIZE { cx: w, cy: h };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                HDC::default(),
                Some(&dst_pt),
                Some(&size),
                layer.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }

        Ok(())
    }

    /// Execute a drawing closure into the premultiplied BGRA DIB and present at the window's current position.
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
        let mut win_rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(hwnd, &mut win_rect);
        }
        self.draw_at(
            hwnd,
            win_rect.left,
            win_rect.top,
            width_px,
            height_px,
            dpi,
            f,
        )
    }
}

/// Immediate-mode drawing surface passed to UI views.
/// Shape of the raised centre section of the floating bar (see [`Canvas::liquid_bar`]).
#[derive(Debug, Clone, Copy)]
pub struct BarBump {
    /// Horizontal centre of the bump.
    pub center_x: f32,
    /// Half-width of the flat raised top section.
    pub half_width: f32,
    /// Horizontal length of each curved shoulder blending into the bar.
    pub shoulder: f32,
    /// How far the bump protrudes beyond the bar edge.
    pub height: f32,
    /// `true` = bump rises above the top edge, `false` = drops below the bottom edge.
    pub upward: bool,
}

pub struct Canvas<'a> {
    d2d: &'a ID2D1Factory,
    target: &'a ID2D1DCRenderTarget,
    brush: &'a ID2D1SolidColorBrush,
    round_stroke: &'a ID2D1StrokeStyle,
    dwrite: &'a IDWriteFactory,
    text_formats: &'a mut HashMap<TextKey, IDWriteTextFormat>,
    bitmaps: &'a mut HashMap<u64, ID2D1Bitmap>,
}

impl<'a> Canvas<'a> {
    /// Execute `f` inside a Direct2D transform (scale around `origin` + vertical translation)
    /// and optional composited group opacity layer for smooth spring open/close transitions.
    pub fn with_layer_transform<F>(
        &mut self,
        origin: Point,
        translate_y: f32,
        scale: f32,
        opacity: f32,
        f: F,
    ) where
        F: FnOnce(&mut Canvas<'_>),
    {
        let opacity = opacity.clamp(0.0, 1.0);
        if opacity <= 0.005 {
            return;
        }
        let s = scale.clamp(0.5, 1.5);
        let identity = Matrix3x2::identity();
        let has_transform = (s - 1.0).abs() > 0.0005 || translate_y.abs() > 0.05;
        let has_opacity = opacity < 0.995;

        if !has_transform && !has_opacity {
            f(self);
            return;
        }

        let mut prev_transform = identity;
        unsafe {
            self.target.GetTransform(&mut prev_transform);
        }

        if has_transform {
            // Translate to -origin, scale by s, translate back to origin + (0, translate_y).
            let tx = origin.x * (1.0 - s);
            let ty = origin.y * (1.0 - s) + translate_y;
            let mat = Matrix3x2 {
                M11: s,
                M12: 0.0,
                M21: 0.0,
                M22: s,
                M31: tx,
                M32: ty,
            };
            unsafe {
                self.target.SetTransform(&mat);
            }
        }

        let pushed_layer = if has_opacity {
            let layer_opt = unsafe { self.target.CreateLayer(None).ok() };
            if let Some(layer) = layer_opt {
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: D2D_RECT_F {
                        left: f32::NEG_INFINITY,
                        top: f32::NEG_INFINITY,
                        right: f32::INFINITY,
                        bottom: f32::INFINITY,
                    },
                    geometricMask: std::mem::ManuallyDrop::new(None),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: identity,
                    opacity,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                unsafe {
                    self.target.PushLayer(&params, &layer);
                }
                true
            } else {
                false
            }
        } else {
            false
        };

        f(self);

        unsafe {
            if pushed_layer {
                self.target.PopLayer();
            }
            if has_transform {
                self.target.SetTransform(&prev_transform);
            }
        }
    }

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

    /// Draw a liquid-glass capsule pill with soft 4-step feathered shadow, tinted vertical glass gradient,
    /// and luminous specular rim highlight that fades smoothly along the top and bottom edges.
    pub fn liquid_pill(&self, rect: Rect, radius: f32, bg: Rgba, accent: Rgba, is_dark: bool) {
        // 1. Soft 4-layer feathered elevation shadow (eliminates harsh double-outline halos)
        let shadow_scale = if is_dark { 1.0 } else { 0.55 };
        for (expand, dy, alpha) in [
            (4.0f32, 6.0f32, 0.035f32),
            (2.5, 4.0, 0.055),
            (1.2, 2.5, 0.085),
            (0.4, 1.2, 0.115),
        ] {
            self.fill_rounded_rect(
                Rect::new(
                    rect.x - expand,
                    rect.y + dy,
                    rect.w + expand * 2.0,
                    rect.h + expand * 0.5,
                ),
                radius + expand,
                Rgba::BLACK.with_alpha(alpha * shadow_scale),
            );
        }

        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };

        // 2. Vertical tinted glass fill gradient
        let top_tint = if is_dark {
            bg.mix(accent, 0.20).mix(Rgba::WHITE, 0.06)
        } else {
            bg.mix(Rgba::WHITE, 0.25)
        };
        let bot_tint = if is_dark {
            bg.mix(Rgba::BLACK, 0.28)
        } else {
            bg.mix(accent, 0.06)
        };
        let fill_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: to_d2d_color(top_tint),
            },
            D2D1_GRADIENT_STOP {
                position: 0.55,
                color: to_d2d_color(bg),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: to_d2d_color(bot_tint),
            },
        ];
        unsafe {
            if let Ok(stop_col) = self.target.CreateGradientStopCollection(
                &fill_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F {
                        x: rect.x,
                        y: rect.y,
                    },
                    endPoint: D2D_POINT_2F {
                        x: rect.x,
                        y: rect.bottom(),
                    },
                };
                if let Ok(grad) = self
                    .target
                    .CreateLinearGradientBrush(&props, None, &stop_col)
                {
                    self.target.FillRoundedRectangle(&rr, &grad);
                } else {
                    self.fill_rounded_rect(rect, radius, bg);
                }
            } else {
                self.fill_rounded_rect(rect, radius, bg);
            }
        }

        // 3. Specular liquid-glass rim border (bright light catch across center, soft on curves)
        let rim_base = if is_dark {
            Rgba::WHITE.mix(accent, 0.28)
        } else {
            Rgba::WHITE.mix(accent, 0.15)
        };
        let rim_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: to_d2d_color(rim_base.with_alpha(0.24)),
            },
            D2D1_GRADIENT_STOP {
                position: 0.25,
                color: to_d2d_color(rim_base.with_alpha(0.50)),
            },
            D2D1_GRADIENT_STOP {
                position: 0.50,
                color: to_d2d_color(Rgba::WHITE.mix(accent, 0.15).with_alpha(0.82)),
            },
            D2D1_GRADIENT_STOP {
                position: 0.75,
                color: to_d2d_color(rim_base.with_alpha(0.50)),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: to_d2d_color(rim_base.with_alpha(0.24)),
            },
        ];
        let inset_rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect.inset(0.6, 0.6)),
            radiusX: (radius - 0.6).max(0.0),
            radiusY: (radius - 0.6).max(0.0),
        };
        unsafe {
            if let Ok(stop_col) = self.target.CreateGradientStopCollection(
                &rim_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F {
                        x: rect.x,
                        y: rect.y,
                    },
                    endPoint: D2D_POINT_2F {
                        x: rect.right(),
                        y: rect.y,
                    },
                };
                if let Ok(grad) = self
                    .target
                    .CreateLinearGradientBrush(&props, None, &stop_col)
                {
                    self.target
                        .DrawRoundedRectangle(&inset_rr, &grad, 1.25, None);
                }
            }
        }

        // 4. Gradient-faded inner top specular highlight (smooth feathered ends, zero hard seams)
        let sheen_w = (rect.w - radius * 1.1).max(0.0);
        if sheen_w > 12.0 {
            let sx = rect.x + (rect.w - sheen_w) * 0.5;
            let sy = rect.y + 1.25;
            let sheen_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: to_d2d_color(Rgba::WHITE.with_alpha(0.0)),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.25,
                    color: to_d2d_color(Rgba::WHITE.with_alpha(0.22)),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.50,
                    color: to_d2d_color(Rgba::WHITE.with_alpha(0.45)),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.75,
                    color: to_d2d_color(Rgba::WHITE.with_alpha(0.22)),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: to_d2d_color(Rgba::WHITE.with_alpha(0.0)),
                },
            ];
            unsafe {
                if let Ok(sc) = self.target.CreateGradientStopCollection(
                    &sheen_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) {
                    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: D2D_POINT_2F { x: sx, y: sy },
                        endPoint: D2D_POINT_2F {
                            x: sx + sheen_w,
                            y: sy,
                        },
                    };
                    if let Ok(grad) = self.target.CreateLinearGradientBrush(&props, None, &sc) {
                        self.target.DrawLine(
                            D2D_POINT_2F { x: sx, y: sy },
                            D2D_POINT_2F {
                                x: sx + sheen_w,
                                y: sy,
                            },
                            &grad,
                            1.1,
                            self.round_stroke,
                        );
                    }
                }
            }
        }
    }

    /// Create a linear gradient brush between two points from `(position, color)` stops.
    pub fn linear_brush(
        &self,
        start: Point,
        end: Point,
        stops: &[(f32, Rgba)],
    ) -> Option<ID2D1LinearGradientBrush> {
        let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|(pos, c)| D2D1_GRADIENT_STOP {
                position: *pos,
                color: to_d2d_color(*c),
            })
            .collect();
        unsafe {
            let col = self
                .target
                .CreateGradientStopCollection(&d2d_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F {
                    x: start.x,
                    y: start.y,
                },
                endPoint: D2D_POINT_2F { x: end.x, y: end.y },
            };
            self.target
                .CreateLinearGradientBrush(&props, None, &col)
                .ok()
        }
    }

    /// Fill a rounded rectangle with a horizontal (left → right) two-colour gradient.
    pub fn fill_rounded_hgradient(&self, rect: Rect, radius: f32, left: Rgba, right: Rgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        match self.linear_brush(
            Point::new(rect.x, rect.y),
            Point::new(rect.right(), rect.y),
            &[(0.0, left), (1.0, right)],
        ) {
            Some(b) => unsafe { self.target.FillRoundedRectangle(&rr, &b) },
            None => self.fill_rounded_rect(rect, radius, right),
        }
    }

    /// Fill a rounded rectangle with a vertical (top → bottom) two-colour gradient.
    pub fn fill_rounded_vgradient(&self, rect: Rect, radius: f32, top: Rgba, bottom: Rgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        match self.linear_brush(
            Point::new(rect.x, rect.y),
            Point::new(rect.x, rect.bottom()),
            &[(0.0, top), (1.0, bottom)],
        ) {
            Some(b) => unsafe { self.target.FillRoundedRectangle(&rr, &b) },
            None => self.fill_rounded_rect(rect, radius, bottom),
        }
    }

    /// Build the outline of a capsule bar with an optional smooth raised "bump" in the middle.
    fn bar_geometry(&self, rect: Rect, bump: Option<BarBump>) -> Option<ID2D1PathGeometry> {
        let r = rect.h * 0.5;
        let (x0, x1, y0, y1) = (rect.x, rect.right(), rect.y, rect.bottom());
        let up = bump.map(|b| b.upward).unwrap_or(true);
        // Built in a frame where the bump sits on the top edge; mirrored vertically when it points down.
        let pt = |x: f32, y: f32| D2D_POINT_2F {
            x,
            y: if up { y } else { y0 + y1 - y },
        };
        let sweep: D2D1_SWEEP_DIRECTION = if up {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        };
        let arc = |x: f32, y: f32| D2D1_ARC_SEGMENT {
            point: pt(x, y),
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: sweep,
            arcSize: D2D1_ARC_SIZE_SMALL,
        };
        unsafe {
            let path = self.d2d.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            sink.BeginFigure(pt(x0 + r, y0), D2D1_FIGURE_BEGIN_FILLED);
            if let Some(b) = bump {
                let l1 = b.center_x - b.half_width;
                let l0 = (l1 - b.shoulder).max(x0 + r);
                let r1 = b.center_x + b.half_width;
                let r0 = (r1 + b.shoulder).min(x1 - r);
                let top = y0 - b.height;
                let sh = b.shoulder;
                sink.AddLine(pt(l0, y0));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(l0 + sh * 0.55, y0),
                    point2: pt(l1 - sh * 0.45, top),
                    point3: pt(l1, top),
                });
                sink.AddLine(pt(r1, top));
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(r1 + sh * 0.45, top),
                    point2: pt(r0 - sh * 0.55, y0),
                    point3: pt(r0, y0),
                });
            }
            sink.AddLine(pt(x1 - r, y0));
            sink.AddArc(&arc(x1, y0 + r));
            sink.AddArc(&arc(x1 - r, y1));
            sink.AddLine(pt(x0 + r, y1));
            sink.AddArc(&arc(x0, y0 + r));
            sink.AddArc(&arc(x0 + r, y0));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().ok()?;
            Some(path)
        }
    }

    /// Draw the floating liquid-glass dock bar: a full capsule with a smooth raised centre bump,
    /// feathered shadow, vertical tinted glass gradient, and a specular rim.
    pub fn liquid_bar(
        &self,
        rect: Rect,
        bump: Option<BarBump>,
        bg: Rgba,
        accent: Rgba,
        is_dark: bool,
    ) {
        let Some(geom) = self.bar_geometry(rect, bump) else {
            self.liquid_pill(rect, rect.h * 0.5, bg, accent, is_dark);
            return;
        };
        let bump_h = bump.map(|b| b.height).unwrap_or(0.0);
        let up = bump.map(|b| b.upward).unwrap_or(true);
        let (top_y, bot_y) = if up {
            (rect.y - bump_h, rect.bottom())
        } else {
            (rect.y, rect.bottom() + bump_h)
        };

        unsafe {
            // 1. Feathered drop shadow (geometry re-filled with small downward offsets).
            let mut prev = Matrix3x2::identity();
            self.target.GetTransform(&mut prev);
            let shadow_scale = if is_dark { 1.0 } else { 0.55 };
            for (dy, alpha) in [(7.0f32, 0.05f32), (4.0, 0.07), (2.0, 0.10)] {
                let mut m = prev;
                m.M31 += dy * prev.M21;
                m.M32 += dy * prev.M22;
                self.target.SetTransform(&m);
                self.set_color(Rgba::BLACK.with_alpha(alpha * shadow_scale));
                self.target.FillGeometry(&geom, self.brush, None);
            }
            self.target.SetTransform(&prev);

            // 2. Vertical glass gradient fill.
            let top_tint = if is_dark {
                bg.mix(accent, 0.16).mix(Rgba::WHITE, 0.10)
            } else {
                bg.mix(Rgba::WHITE, 0.30)
            };
            let bot_tint = if is_dark {
                bg.mix(Rgba::BLACK, 0.30)
            } else {
                bg.mix(accent, 0.06)
            };
            match self.linear_brush(
                Point::new(rect.x, top_y),
                Point::new(rect.x, bot_y),
                &[(0.0, top_tint), (0.5, bg), (1.0, bot_tint)],
            ) {
                Some(b) => self.target.FillGeometry(&geom, &b, None),
                None => {
                    self.set_color(bg);
                    self.target.FillGeometry(&geom, self.brush, None);
                }
            }

            // 3. Specular rim: brightest across the centre, softer towards the capsule ends.
            let rim = if is_dark {
                Rgba::WHITE.mix(accent, 0.22)
            } else {
                Rgba::WHITE.mix(accent, 0.12)
            };
            if let Some(b) = self.linear_brush(
                Point::new(rect.x, rect.y),
                Point::new(rect.right(), rect.y),
                &[
                    (0.0, rim.with_alpha(0.22)),
                    (0.3, rim.with_alpha(0.42)),
                    (0.5, Rgba::WHITE.with_alpha(0.70)),
                    (0.7, rim.with_alpha(0.42)),
                    (1.0, rim.with_alpha(0.22)),
                ],
            ) {
                self.target.DrawGeometry(&geom, &b, 1.2, self.round_stroke);
            }
        }
    }

    /// Draw a smooth glowing polyline sparkline for live telemetry (CPU waveform).
    pub fn draw_sparkline(&self, rect: Rect, samples: &[f32], color: Rgba) {
        if samples.len() < 2 || rect.w <= 4.0 || rect.h <= 4.0 {
            return;
        }
        let n = samples.len();
        let step_x = rect.w / ((n - 1) as f32);
        let pts: Vec<Point> = samples
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let frac = (v / 100.0).clamp(0.04, 0.96);
                Point::new(rect.x + (i as f32) * step_x, rect.bottom() - frac * rect.h)
            })
            .collect();

        // Soft outer glow pass
        for seg in pts.windows(2) {
            self.draw_line(seg[0], seg[1], 4.0, color.with_alpha(0.24));
        }
        // Crisp foreground curve
        for seg in pts.windows(2) {
            self.draw_line(seg[0], seg[1], 1.75, color);
        }
    }

    /// Draw a crisp microchip CPU icon.
    pub fn draw_cpu_icon(&self, rect: Rect, color: Rgba) {
        let die = rect.inset(3.5, 3.5);
        self.stroke_rounded_rect(die, 2.0, 1.25, color);
        let core = die.inset(2.5, 2.5);
        self.fill_rounded_rect(core, 1.0, color.with_alpha(color.a * 0.35));
        for i in 0..3 {
            let t = 0.25 + (i as f32) * 0.25;
            let px = die.x + die.w * t;
            let py = die.y + die.h * t;
            // Top & bottom pins
            self.draw_line(
                Point::new(px, rect.y + 0.5),
                Point::new(px, die.y),
                1.1,
                color,
            );
            self.draw_line(
                Point::new(px, die.bottom()),
                Point::new(px, rect.bottom() - 0.5),
                1.1,
                color,
            );
            // Left & right pins
            self.draw_line(
                Point::new(rect.x + 0.5, py),
                Point::new(die.x, py),
                1.1,
                color,
            );
            self.draw_line(
                Point::new(die.right(), py),
                Point::new(rect.right() - 0.5, py),
                1.1,
                color,
            );
        }
    }

    /// Draw a crisp 2x2 rounded-square Start / Apps grid icon.
    pub fn draw_grid_icon(&self, rect: Rect, color: Rgba) {
        let gap = 2.6;
        let cell = ((rect.w.min(rect.h) - gap) * 0.5).max(3.0);
        let ox = rect.x + (rect.w - (cell * 2.0 + gap)) * 0.5;
        let oy = rect.y + (rect.h - (cell * 2.0 + gap)) * 0.5;
        for row in 0..2 {
            for col in 0..2 {
                let r = Rect::new(
                    ox + (col as f32) * (cell + gap),
                    oy + (row as f32) * (cell + gap),
                    cell,
                    cell,
                );
                let alpha = if row == 0 && col == 0 { 1.0 } else { 0.86 };
                self.fill_rounded_rect(r, 2.2, color.with_alpha(color.a * alpha));
            }
        }
    }

    /// Draw a crisp Wi-Fi signal icon (3 arcs + dot).
    pub fn draw_wifi_icon(&self, rect: Rect, color: Rgba) {
        let cx = rect.center().x;
        let by = rect.bottom() - 2.5;
        self.fill_circle(Point::new(cx, by), 1.4, color);
        for (idx, radius) in [4.5f32, 7.8, 11.0].iter().enumerate() {
            let steps = 8;
            let start_deg = -135.0f32;
            let end_deg = -45.0f32;
            let alpha = 1.0 - (idx as f32) * 0.12;
            let c = color.with_alpha(color.a * alpha);
            for s in 0..steps {
                let a0 =
                    (start_deg + (end_deg - start_deg) * (s as f32 / steps as f32)).to_radians();
                let a1 = (start_deg + (end_deg - start_deg) * ((s + 1) as f32 / steps as f32))
                    .to_radians();
                let p0 = Point::new(cx + radius * a0.cos(), by + radius * a0.sin());
                let p1 = Point::new(cx + radius * a1.cos(), by + radius * a1.sin());
                self.draw_line(p0, p1, 1.35, c);
            }
        }
    }

    /// Draw a crisp speaker / volume icon.
    pub fn draw_speaker_icon(&self, rect: Rect, muted: bool, color: Rgba) {
        let cy = rect.center().y;
        let x0 = rect.x + 1.5;
        // Speaker body
        self.fill_rounded_rect(Rect::new(x0, cy - 2.5, 3.2, 5.0), 0.8, color);
        // Speaker cone
        self.draw_line(
            Point::new(x0 + 3.0, cy - 2.5),
            Point::new(x0 + 7.2, cy - 5.2),
            1.5,
            color,
        );
        self.draw_line(
            Point::new(x0 + 7.2, cy - 5.2),
            Point::new(x0 + 7.2, cy + 5.2),
            1.5,
            color,
        );
        self.draw_line(
            Point::new(x0 + 7.2, cy + 5.2),
            Point::new(x0 + 3.0, cy + 2.5),
            1.5,
            color,
        );
        if muted {
            let mx = x0 + 10.0;
            self.draw_line(
                Point::new(mx, cy - 3.0),
                Point::new(mx + 4.5, cy + 3.0),
                1.4,
                color,
            );
            self.draw_line(
                Point::new(mx + 4.5, cy - 3.0),
                Point::new(mx, cy + 3.0),
                1.4,
                color,
            );
        } else {
            for r in [3.4f32, 6.0] {
                let steps = 6;
                for s in 0..steps {
                    let a0 = (-42.0 + 84.0 * (s as f32 / steps as f32)).to_radians();
                    let a1 = (-42.0 + 84.0 * ((s + 1) as f32 / steps as f32)).to_radians();
                    let ox = x0 + 7.4;
                    self.draw_line(
                        Point::new(ox + r * a0.cos(), cy + r * a0.sin()),
                        Point::new(ox + r * a1.cos(), cy + r * a1.sin()),
                        1.3,
                        color,
                    );
                }
            }
        }
    }

    /// Draw a crisp horizontal battery icon with fill level.
    pub fn draw_battery_icon(&self, rect: Rect, pct: u8, color: Rgba, fill_color: Rgba) {
        let body = Rect::new(rect.x, rect.center().y - 4.8, rect.w - 2.5, 9.6);
        self.stroke_rounded_rect(body, 2.2, 1.25, color);
        // Terminal nub
        self.fill_rounded_rect(
            Rect::new(body.right() + 0.6, rect.center().y - 2.0, 1.8, 4.0),
            0.8,
            color,
        );
        let inner_w = ((body.w - 4.0) * (pct.min(100) as f32 / 100.0)).max(2.0);
        self.fill_rounded_rect(
            Rect::new(body.x + 2.0, body.y + 2.0, inner_w, body.h - 4.0),
            1.0,
            fill_color,
        );
    }

    /// Draw a crisp vector Settings gear icon (true transparent center hole via stroked ring).
    pub fn draw_gear_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let outer = rect.w.min(rect.h) * 0.40;
        let ring_r = outer * 0.62;
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let p0 = Point::new(
                c.x + (outer * 0.78) * angle.cos(),
                c.y + (outer * 0.78) * angle.sin(),
            );
            let p1 = Point::new(
                c.x + (outer * 1.12) * angle.cos(),
                c.y + (outer * 1.12) * angle.sin(),
            );
            self.draw_line(p0, p1, 2.3, color);
        }
        self.stroke_circle(c, ring_r, 2.4, color);
    }

    /// Draw a crisp vector Play triangle icon.
    pub fn draw_play_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let s = rect.w.min(rect.h) * 0.32;
        let x0 = c.x - s * 0.70;
        let x1 = c.x + s * 0.95;
        let y_top = c.y - s * 0.85;
        let y_bot = c.y + s * 0.85;
        self.draw_line(Point::new(x0, y_top), Point::new(x1, c.y), 2.1, color);
        self.draw_line(Point::new(x1, c.y), Point::new(x0, y_bot), 2.1, color);
        self.draw_line(Point::new(x0, y_bot), Point::new(x0, y_top), 2.1, color);
        // Inner fill stroke so the triangle looks solid and bold
        self.draw_line(
            Point::new(x0 + 1.6, c.y - s * 0.35),
            Point::new(x1 - 2.0, c.y),
            2.2,
            color,
        );
        self.draw_line(
            Point::new(x0 + 1.6, c.y + s * 0.35),
            Point::new(x1 - 2.0, c.y),
            2.2,
            color,
        );
    }

    /// Draw a crisp vector Pause icon (two rounded vertical bars).
    pub fn draw_pause_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let h = rect.h.min(rect.w) * 0.56;
        let bw = (h * 0.28).clamp(2.2, 3.4);
        let gap = bw * 1.1;
        self.fill_rounded_rect(
            Rect::new(c.x - gap * 0.5 - bw, c.y - h * 0.5, bw, h),
            bw * 0.45,
            color,
        );
        self.fill_rounded_rect(
            Rect::new(c.x + gap * 0.5, c.y - h * 0.5, bw, h),
            bw * 0.45,
            color,
        );
    }

    /// Draw a crisp vector Previous-track icon.
    pub fn draw_prev_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let s = rect.w.min(rect.h) * 0.28;
        self.draw_line(
            Point::new(c.x - s * 1.15, c.y - s * 0.85),
            Point::new(c.x - s * 1.15, c.y + s * 0.85),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x + s * 0.95, c.y - s * 0.85),
            Point::new(c.x - s * 0.55, c.y),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x - s * 0.55, c.y),
            Point::new(c.x + s * 0.95, c.y + s * 0.85),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x + s * 0.95, c.y - s * 0.85),
            Point::new(c.x + s * 0.95, c.y + s * 0.85),
            1.8,
            color,
        );
    }

    /// Draw a crisp vector Next-track icon.
    pub fn draw_next_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let s = rect.w.min(rect.h) * 0.28;
        self.draw_line(
            Point::new(c.x + s * 1.15, c.y - s * 0.85),
            Point::new(c.x + s * 1.15, c.y + s * 0.85),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x - s * 0.95, c.y - s * 0.85),
            Point::new(c.x + s * 0.55, c.y),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x + s * 0.55, c.y),
            Point::new(c.x - s * 0.95, c.y + s * 0.85),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x - s * 0.95, c.y - s * 0.85),
            Point::new(c.x - s * 0.95, c.y + s * 0.85),
            1.8,
            color,
        );
    }

    /// Draw a crisp vector music note icon (no emoji substitution).
    pub fn draw_music_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let s = rect.w.min(rect.h) * 0.36;
        let x1 = c.x - s * 0.45;
        let x2 = c.x + s * 0.65;
        let y_top = c.y - s * 0.80;
        let y_bot = c.y + s * 0.55;
        self.draw_line(
            Point::new(x1, y_top + 1.5),
            Point::new(x2, y_top - 1.5),
            2.0,
            color,
        );
        self.draw_line(
            Point::new(x1, y_top + 1.5),
            Point::new(x1, y_bot),
            1.6,
            color,
        );
        self.draw_line(
            Point::new(x2, y_top - 1.5),
            Point::new(x2, y_bot - 2.0),
            1.6,
            color,
        );
        self.fill_circle(Point::new(x1 - 1.5, y_bot), (s * 0.36).max(2.0), color);
        self.fill_circle(
            Point::new(x2 - 1.5, y_bot - 2.0),
            (s * 0.36).max(2.0),
            color,
        );
    }

    /// Draw a crisp vector overlapping-windows icon (for Workspaces tab).
    pub fn draw_workspaces_icon(&self, rect: Rect, color: Rgba) {
        let s = rect.w.min(rect.h) * 0.58;
        let r1 = Rect::new(rect.center().x - s * 0.68, rect.center().y - s * 0.68, s, s);
        let r2 = Rect::new(rect.center().x - s * 0.30, rect.center().y - s * 0.30, s, s);
        self.stroke_rounded_rect(r1, 2.2, 1.4, color.with_alpha(color.a * 0.65));
        self.stroke_rounded_rect(r2, 2.2, 1.5, color);
    }

    /// Draw a crisp vector clipboard icon (for the Clipboard History button on the bar).
    pub fn draw_clipboard_icon(&self, rect: Rect, color: Rgba) {
        let board = Rect::new(
            rect.x + rect.w * 0.16,
            rect.y + rect.h * 0.18,
            rect.w * 0.68,
            rect.h * 0.76,
        );
        self.stroke_rounded_rect(board, 2.6, 1.4, color);
        let clip_w = board.w * 0.48;
        let clip = Rect::new(
            board.center().x - clip_w * 0.5,
            rect.y + rect.h * 0.06,
            clip_w,
            rect.h * 0.20,
        );
        self.fill_rounded_rect(clip, 1.8, color);
        let lx0 = board.x + board.w * 0.22;
        let lx1 = board.right() - board.w * 0.22;
        self.draw_line(
            Point::new(lx0, board.y + board.h * 0.44),
            Point::new(lx1, board.y + board.h * 0.44),
            1.25,
            color.with_alpha(color.a * 0.85),
        );
        self.draw_line(
            Point::new(lx0, board.y + board.h * 0.68),
            Point::new(lx0 + (lx1 - lx0) * 0.72, board.y + board.h * 0.68),
            1.25,
            color.with_alpha(color.a * 0.85),
        );
    }

    /// Draw a crisp vector checkbox (avoids blurry Unicode checkbox glyphs).
    pub fn draw_checkbox(&self, rect: Rect, checked: bool, border: Rgba, accent: Rgba) {
        if checked {
            self.fill_rounded_rect(rect, 4.0, accent);
            let p0 = Point::new(rect.x + rect.w * 0.24, rect.y + rect.h * 0.52);
            let p1 = Point::new(rect.x + rect.w * 0.44, rect.y + rect.h * 0.72);
            let p2 = Point::new(rect.x + rect.w * 0.78, rect.y + rect.h * 0.30);
            self.draw_line(p0, p1, 1.7, Rgba::from_hex(0x0B1014));
            self.draw_line(p1, p2, 1.7, Rgba::from_hex(0x0B1014));
        } else {
            self.stroke_rounded_rect(rect, 4.0, 1.3, border);
        }
    }

    /// Draw a modern Windows 11 pill toggle switch with circular thumb knob.
    pub fn draw_toggle_switch(&self, rect: Rect, enabled: bool, track_off: Rgba, accent: Rgba) {
        let r = rect.h * 0.5;
        if enabled {
            self.fill_rounded_rect(rect, r, accent);
        } else {
            self.fill_rounded_rect(rect, r, track_off);
            self.stroke_rounded_rect(rect.inset(0.5, 0.5), r, 1.1, Rgba::WHITE.with_alpha(0.18));
        }
        let knob_r = (rect.h * 0.36).max(4.0);
        let knob_x = if enabled {
            rect.right() - rect.h * 0.5
        } else {
            rect.x + rect.h * 0.5
        };
        let knob_color = if enabled {
            Rgba::from_hex(0x0B1014)
        } else {
            Rgba::WHITE.with_alpha(0.85)
        };
        self.fill_circle(Point::new(knob_x, rect.center().y), knob_r, knob_color);
    }

    /// Draw a crisp vector Bluetooth icon.
    pub fn draw_bluetooth_icon(&self, rect: Rect, color: Rgba) {
        let cx = rect.center().x;
        let cy = rect.center().y;
        let h = rect.h * 0.44;
        let w = rect.w * 0.28;
        let top = Point::new(cx, cy - h);
        let bot = Point::new(cx, cy + h);
        let r_top = Point::new(cx + w, cy - h * 0.45);
        let r_bot = Point::new(cx + w, cy + h * 0.45);
        let l_top = Point::new(cx - w * 0.85, cy - h * 0.42);
        let l_bot = Point::new(cx - w * 0.85, cy + h * 0.42);

        self.draw_line(top, bot, 1.5, color);
        self.draw_line(top, r_top, 1.5, color);
        self.draw_line(r_top, l_bot, 1.5, color);
        self.draw_line(bot, r_bot, 1.5, color);
        self.draw_line(r_bot, l_top, 1.5, color);
    }

    /// Draw a crisp vector airplane / flight-mode icon.
    pub fn draw_airplane_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let s = rect.w.min(rect.h) * 0.40;
        // Fuselage
        self.draw_line(
            Point::new(c.x - s, c.y),
            Point::new(c.x + s, c.y),
            1.8,
            color,
        );
        // Main wings
        self.draw_line(
            Point::new(c.x + s * 0.15, c.y),
            Point::new(c.x - s * 0.25, c.y - s * 0.85),
            1.8,
            color,
        );
        self.draw_line(
            Point::new(c.x + s * 0.15, c.y),
            Point::new(c.x - s * 0.25, c.y + s * 0.85),
            1.8,
            color,
        );
        // Tail
        self.draw_line(
            Point::new(c.x - s * 0.72, c.y),
            Point::new(c.x - s * 0.95, c.y - s * 0.42),
            1.5,
            color,
        );
        self.draw_line(
            Point::new(c.x - s * 0.72, c.y),
            Point::new(c.x - s * 0.95, c.y + s * 0.42),
            1.5,
            color,
        );
    }

    /// Draw a crisp vector brightness / sun-dot icon.
    pub fn draw_brightness_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let r = rect.w.min(rect.h) * 0.20;
        self.stroke_circle(c, r, 1.5, color);
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let p0 = Point::new(c.x + (r * 1.55) * a.cos(), c.y + (r * 1.55) * a.sin());
            let p1 = Point::new(c.x + (r * 2.15) * a.cos(), c.y + (r * 2.15) * a.sin());
            self.draw_line(p0, p1, 1.4, color);
        }
    }

    /// Draw a circular ring progress gauge (full smooth track circle + round-capped progress arc).
    pub fn draw_ring_gauge(
        &self,
        center: Point,
        radius: f32,
        fraction: f32,
        track: Rgba,
        fill: Rgba,
    ) {
        self.stroke_circle(center, radius, 2.6, track);
        let segs = 48;
        let filled_segs = ((fraction.clamp(0.05, 1.0)) * segs as f32).round() as usize;
        for i in 0..filled_segs {
            let a0 =
                -std::f32::consts::FRAC_PI_2 + (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = -std::f32::consts::FRAC_PI_2
                + ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let p0 = Point::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
            let p1 = Point::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
            self.draw_line(p0, p1, 2.6, fill);
        }
    }

    /// Draw a vertical rounded progress bar (used for CPU / RAM / Disk meters on the Dashboard).
    pub fn draw_vertical_bar(&self, rect: Rect, fraction: f32, track: Rgba, fill: Rgba) {
        let r = rect.w * 0.5;
        self.fill_rounded_rect(rect, r, track);
        let fill_h = (rect.h * fraction.clamp(0.05, 1.0)).max(rect.w);
        self.fill_rounded_rect(
            Rect::new(rect.x, rect.bottom() - fill_h, rect.w, fill_h),
            r,
            fill,
        );
    }

    /// Draw a radial audio spectrum visualizer ring around a circular album/disc center.
    pub fn draw_radial_visualizer(
        &self,
        center: Point,
        inner_radius: f32,
        max_bar: f32,
        phase: f32,
        playing: bool,
        color: Rgba,
    ) {
        let bars = 40usize;
        for i in 0..bars {
            let angle =
                (i as f32 / bars as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let wave = if playing {
                let a = ((i as f32) * 0.65 + phase * 2.0).sin() * 0.5 + 0.5;
                let b = ((i as f32) * 1.35 - phase * 1.4).cos() * 0.5 + 0.5;
                let c = ((i as f32) * 0.30 + phase).sin() * 0.5 + 0.5;
                (a * 0.45 + b * 0.35 + c * 0.20).clamp(0.15, 1.0)
            } else {
                0.22 + 0.08 * ((i as f32) * 0.7 + phase).sin().abs()
            };
            let len = 4.0 + wave * max_bar;
            let r0 = inner_radius + 3.0;
            let r1 = r0 + len;
            let p0 = Point::new(center.x + r0 * angle.cos(), center.y + r0 * angle.sin());
            let p1 = Point::new(center.x + r1 * angle.cos(), center.y + r1 * angle.sin());
            let alpha = 0.55 + 0.45 * wave;
            self.draw_line(p0, p1, 2.4, color.with_alpha(alpha));
        }
    }

    /// Draw a crisp vector Sun icon (for the Dashboard weather/greeting card).
    pub fn draw_sun_icon(&self, rect: Rect, color: Rgba) {
        let c = rect.center();
        let r = rect.w.min(rect.h) * 0.24;
        self.fill_circle(c, r, color);
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let p0 = Point::new(c.x + (r * 1.45) * a.cos(), c.y + (r * 1.45) * a.sin());
            let p1 = Point::new(c.x + (r * 2.0) * a.cos(), c.y + (r * 2.0) * a.sin());
            self.draw_line(p0, p1, 2.0, color);
        }
    }

    /// Draw a minimalist cute bongo-cat desk mascot that taps its paws when music is playing!
    pub fn draw_bongo_cat(
        &self,
        rect: Rect,
        phase: f32,
        playing: bool,
        stroke: Rgba,
        accent: Rgba,
    ) {
        let cx = rect.center().x;
        let desk_y = rect.bottom() - 8.0;
        let head_r_w = (rect.w * 0.34).min(38.0);
        let head_r_h = (rect.h * 0.38).min(24.0);
        let head_y = desk_y - head_r_h * 0.78;

        // Soft white/light cat silhouette
        let body = Rect::new(
            cx - head_r_w,
            head_y - head_r_h,
            head_r_w * 2.0,
            head_r_h * 1.75,
        );
        self.fill_rounded_rect(body, head_r_h * 0.85, Rgba::WHITE.with_alpha(0.92));
        self.stroke_rounded_rect(body, head_r_h * 0.85, 1.8, stroke);

        // Ears (left & right triangles)
        let ear_w = head_r_w * 0.32;
        let ear_h = head_r_h * 0.48;
        let l_ear_x = cx - head_r_w * 0.62;
        let r_ear_x = cx + head_r_w * 0.62;
        let ear_base_y = head_y - head_r_h * 0.72;
        self.draw_line(
            Point::new(l_ear_x - ear_w * 0.4, ear_base_y),
            Point::new(l_ear_x - ear_w * 0.1, ear_base_y - ear_h),
            1.8,
            stroke,
        );
        self.draw_line(
            Point::new(l_ear_x - ear_w * 0.1, ear_base_y - ear_h),
            Point::new(l_ear_x + ear_w * 0.5, ear_base_y),
            1.8,
            stroke,
        );
        self.draw_line(
            Point::new(r_ear_x - ear_w * 0.5, ear_base_y),
            Point::new(r_ear_x + ear_w * 0.1, ear_base_y - ear_h),
            1.8,
            stroke,
        );
        self.draw_line(
            Point::new(r_ear_x + ear_w * 0.1, ear_base_y - ear_h),
            Point::new(r_ear_x + ear_w * 0.4, ear_base_y),
            1.8,
            stroke,
        );

        // Eyes & tiny ":3" mouth
        let eye_y = head_y - head_r_h * 0.12;
        self.fill_circle(Point::new(cx - head_r_w * 0.30, eye_y), 2.1, stroke);
        self.fill_circle(Point::new(cx + head_r_w * 0.30, eye_y), 2.1, stroke);
        // Rosy blush
        self.fill_circle(
            Point::new(cx - head_r_w * 0.44, eye_y + 4.5),
            2.4,
            accent.with_alpha(0.45),
        );
        self.fill_circle(
            Point::new(cx + head_r_w * 0.44, eye_y + 4.5),
            2.4,
            accent.with_alpha(0.45),
        );
        // Cute mouth
        self.draw_line(
            Point::new(cx - 3.5, eye_y + 4.5),
            Point::new(cx, eye_y + 6.5),
            1.5,
            stroke,
        );
        self.draw_line(
            Point::new(cx, eye_y + 6.5),
            Point::new(cx + 3.5, eye_y + 4.5),
            1.5,
            stroke,
        );

        // Desk line
        self.draw_line(
            Point::new(rect.x + 8.0, desk_y),
            Point::new(rect.right() - 8.0, desk_y),
            1.8,
            stroke.with_alpha(0.7),
        );

        // Animated tapping paws
        let left_up = playing && phase.sin() > 0.0;
        let right_up = playing && phase.sin() <= 0.0;
        let lp_y = if left_up { desk_y - 10.0 } else { desk_y - 3.0 };
        let rp_y = if right_up {
            desk_y - 10.0
        } else {
            desk_y - 3.0
        };
        self.fill_circle(
            Point::new(cx - head_r_w * 0.65, lp_y),
            5.2,
            Rgba::WHITE.with_alpha(0.95),
        );
        self.fill_circle(
            Point::new(cx + head_r_w * 0.65, rp_y),
            5.2,
            Rgba::WHITE.with_alpha(0.95),
        );
        // Tiny beat tap sparks on desk
        if playing {
            let tap_x = if left_up {
                cx + head_r_w * 0.65
            } else {
                cx - head_r_w * 0.65
            };
            self.draw_line(
                Point::new(tap_x - 6.0, desk_y + 3.5),
                Point::new(tap_x + 6.0, desk_y + 3.5),
                1.6,
                accent,
            );
        }
    }

    /// Draw a floating glass card/island with soft drop shadow, fill, subtle border, and inner top specular rim.
    pub fn glass_island(&self, rect: Rect, radius: f32, bg: Rgba, border: Rgba, highlight: Rgba) {
        // Soft layered elevation shadow so floating islands separate cleanly from any desktop wallpaper.
        self.fill_rounded_rect(
            Rect::new(rect.x - 1.5, rect.y + 3.5, rect.w + 3.0, rect.h + 1.5),
            radius + 1.5,
            Rgba::BLACK.with_alpha(0.14),
        );
        self.fill_rounded_rect(
            Rect::new(rect.x - 0.5, rect.y + 1.5, rect.w + 1.0, rect.h + 0.5),
            radius + 0.5,
            Rgba::BLACK.with_alpha(0.22),
        );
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

    pub fn stroke_circle(&self, center: Point, radius: f32, width: f32, color: Rgba) {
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
            self.target
                .DrawEllipse(&ellipse, self.brush, width, self.round_stroke);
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
                self.round_stroke,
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

    pub fn draw_bgra_icon(&mut self, cache_key: u64, rect: Rect, size: u32, bgra: &[u8]) {
        if size == 0 || bgra.len() < (size * size * 4) as usize {
            return;
        }
        let bitmap = if let Some(bmp) = self.bitmaps.get(&cache_key) {
            bmp.clone()
        } else {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let created = unsafe {
                self.target.CreateBitmap(
                    D2D_SIZE_U {
                        width: size,
                        height: size,
                    },
                    Some(bgra.as_ptr().cast()),
                    size * 4,
                    &props,
                )
            };
            let Ok(bmp) = created else { return };
            if self.bitmaps.len() > 256 {
                self.bitmaps.clear();
            }
            self.bitmaps.insert(cache_key, bmp.clone());
            bmp
        };

        let dst = to_d2d_rect(rect);
        unsafe {
            self.target.DrawBitmap(
                &bitmap,
                Some(&dst),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    /// Draw a premultiplied BGRA32 bitmap clipped to a rounded rectangle (use `radius = rect.w * 0.5` for a circle).
    pub fn draw_bgra_rounded(
        &mut self,
        cache_key: u64,
        rect: Rect,
        radius: f32,
        size: u32,
        bgra: &[u8],
    ) {
        if size == 0 || bgra.len() < (size * size * 4) as usize {
            return;
        }
        let rr = D2D1_ROUNDED_RECT {
            rect: to_d2d_rect(rect),
            radiusX: radius,
            radiusY: radius,
        };
        let geom = unsafe { self.d2d.CreateRoundedRectangleGeometry(&rr).ok() };
        let layer = unsafe { self.target.CreateLayer(None).ok() };
        if let (Some(geom), Some(layer)) = (geom, layer) {
            let mut params = D2D1_LAYER_PARAMETERS {
                contentBounds: to_d2d_rect(rect),
                geometricMask: std::mem::ManuallyDrop::new(Some(geom.into())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            unsafe {
                self.target.PushLayer(&params, &layer);
            }
            self.draw_bgra_icon(cache_key, rect, size, bgra);
            unsafe {
                self.target.PopLayer();
                std::mem::ManuallyDrop::drop(&mut params.geometricMask);
            }
        } else {
            self.draw_bgra_icon(cache_key, rect, size, bgra);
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
        let snapped = Rect::new(
            rect.x.round(),
            rect.y.round(),
            rect.w.round().max(1.0),
            rect.h.round().max(1.0),
        );
        unsafe {
            self.target.DrawText(
                &wide,
                &format,
                &to_d2d_rect(snapped),
                self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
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
