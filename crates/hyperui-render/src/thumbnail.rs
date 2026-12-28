//! Safe RAII wrapper for live Windows DWM window thumbnails.

use hyperui_theme::Rect;
use windows::core::Result;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY,
    DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
};

/// Live DWM thumbnail handle that automatically unregisters when dropped.
pub struct DwmThumbnail {
    handle: isize,
}

impl DwmThumbnail {
    pub fn register(dest_hwnd: HWND, source_hwnd: HWND) -> Result<Self> {
        let handle = unsafe { DwmRegisterThumbnail(dest_hwnd, source_hwnd)? };
        Ok(Self { handle })
    }

    pub fn source_size(&self) -> Option<(i32, i32)> {
        unsafe {
            DwmQueryThumbnailSourceSize(self.handle)
                .ok()
                .map(|sz| (sz.cx, sz.cy))
        }
    }

    /// Position the thumbnail inside `dest` (physical pixels), preserving aspect ratio.
    pub fn update(&self, dest: Rect, opacity: u8, visible: bool) -> Result<()> {
        let fitted = if let Some((sw, sh)) = self.source_size() {
            if sw > 0 && sh > 0 {
                let scale = (dest.w / sw as f32).min(dest.h / sh as f32);
                let w = sw as f32 * scale;
                let h = sh as f32 * scale;
                let x = dest.x + (dest.w - w) * 0.5;
                let y = dest.y + (dest.h - h) * 0.5;
                Rect::new(x, y, w, h)
            } else {
                dest
            }
        } else {
            dest
        };

        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_OPACITY
                | DWM_TNP_VISIBLE
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT {
                left: fitted.x.round() as i32,
                top: fitted.y.round() as i32,
                right: fitted.right().round() as i32,
                bottom: fitted.bottom().round() as i32,
            },
            opacity,
            fVisible: visible.into(),
            fSourceClientAreaOnly: false.into(),
            ..Default::default()
        };

        unsafe { DwmUpdateThumbnailProperties(self.handle, &props) }
    }
}

impl Drop for DwmThumbnail {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                let _ = DwmUnregisterThumbnail(self.handle);
            }
            self.handle = 0;
        }
    }
}
