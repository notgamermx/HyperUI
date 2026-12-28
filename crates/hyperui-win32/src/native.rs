//! Safe Rust bindings to the C++20 Win32/GDI/WIC native helper (`hyperui_native.cpp`).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

extern "C" {
    fn hyperui_extract_hwnd_icon_bgra(hwnd_raw: isize, size: i32, out_bgra: *mut u8) -> bool;
    fn hyperui_extract_path_icon_bgra(path_utf16: *const u16, size: i32, out_bgra: *mut u8)
        -> bool;
    fn hyperui_sample_wallpaper_rgb(out_rgb: *mut u8, grid_w: i32, grid_h: i32) -> bool;
    fn hyperui_decode_image_bgra(
        data: *const u8,
        len: usize,
        target_size: i32,
        out_bgra: *mut u8,
    ) -> bool;
    fn hyperui_play_notification_sound();
}

/// Premultiplied BGRA32 icon bitmap extracted by the C++ GDI/Shell helper.
#[derive(Debug, Clone)]
pub struct IconBitmap {
    pub size: u32,
    pub bgra: Vec<u8>,
}

/// Extract a running window's application icon as premultiplied BGRA32.
pub fn extract_window_icon(hwnd_raw: isize, size: u32) -> Option<IconBitmap> {
    let size = size.clamp(16, 128);
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let ok = unsafe { hyperui_extract_hwnd_icon_bgra(hwnd_raw, size as i32, bgra.as_mut_ptr()) };
    if ok {
        Some(IconBitmap { size, bgra })
    } else {
        None
    }
}

/// Extract a file or shortcut (`.lnk` / `.exe`) icon as premultiplied BGRA32.
pub fn extract_path_icon(path: &Path, size: u32) -> Option<IconBitmap> {
    let size = size.clamp(16, 128);
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let ok =
        unsafe { hyperui_extract_path_icon_bgra(wide.as_ptr(), size as i32, bgra.as_mut_ptr()) };
    if ok {
        Some(IconBitmap { size, bgra })
    } else {
        None
    }
}

/// Sample the current Windows wallpaper down to a compact RGB24 buffer via WIC.
pub fn sample_wallpaper_rgb(grid_w: u32, grid_h: u32) -> Option<Vec<u8>> {
    let w = grid_w.clamp(4, 128);
    let h = grid_h.clamp(4, 128);
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let ok = unsafe { hyperui_sample_wallpaper_rgb(rgb.as_mut_ptr(), w as i32, h as i32) };
    if ok {
        Some(rgb)
    } else {
        None
    }
}

/// Decode an encoded image buffer (PNG/JPEG/BMP/WebP) to a square premultiplied BGRA32 bitmap via WIC.
pub fn decode_image_bgra(data: &[u8], target_size: u32) -> Option<IconBitmap> {
    if data.is_empty() {
        return None;
    }
    let size = target_size.clamp(16, 512);
    let mut bgra = vec![0u8; (size * size * 4) as usize];
    let ok = unsafe {
        hyperui_decode_image_bgra(data.as_ptr(), data.len(), size as i32, bgra.as_mut_ptr())
    };
    if ok {
        Some(IconBitmap { size, bgra })
    } else {
        None
    }
}

/// Play the native Windows notification chime asynchronously.
pub fn play_notification_sound() {
    unsafe {
        hyperui_play_notification_sound();
    }
}
