//! Windows 11 DWM glass backdrop, rounded corners, and dark-mode frame attributes.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_AUTO, DWMSBT_MAINWINDOW,
    DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND, DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::UI::Controls::MARGINS;

/// Backdrop blur material supported by Windows 11 DWM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropKind {
    /// Translucent acrylic blur (ideal for floating glass islands & popovers).
    Acrylic,
    /// Subtle wallpaper-tinted Mica backdrop (ideal for tonal panels).
    Mica,
    /// Mica Alt / Tabbed backdrop.
    MicaAlt,
    /// Transparent glass sheet with custom Direct2D drawing only.
    TransparentSheet,
}

/// Configure a borderless Win32 window for Windows 11 glass compositing.
pub fn apply_glass_backdrop(hwnd: HWND, kind: BackdropKind, dark_mode: bool, round_corners: bool) {
    unsafe {
        // Extend the DWM frame across the entire client area for per-pixel alpha compositing.
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        let dark: u32 = if dark_mode { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );

        let corner = if round_corners {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of_val(&corner) as u32,
        );

        let no_border = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&no_border as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );

        let backdrop: DWM_SYSTEMBACKDROP_TYPE = match kind {
            BackdropKind::Acrylic => DWMSBT_TRANSIENTWINDOW,
            BackdropKind::Mica => DWMSBT_MAINWINDOW,
            BackdropKind::MicaAlt => DWMSBT_TABBEDWINDOW,
            BackdropKind::TransparentSheet => DWMSBT_AUTO,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const DWM_SYSTEMBACKDROP_TYPE).cast(),
            std::mem::size_of_val(&backdrop) as u32,
        );
    }
}
