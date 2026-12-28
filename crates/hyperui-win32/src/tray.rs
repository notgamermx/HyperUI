//! System tray icon management and single-instance IPC signaling.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, LoadIconW, PostMessageW, HICON, IDI_APPLICATION, WM_APP,
};

pub const HYPERUI_WINDOW_CLASS: PCWSTR = w!("HyperUIShellHostWindow");
pub const WM_HYPERUI_TRAY: u32 = WM_APP + 1;
pub const WM_HYPERUI_QUIT: u32 = WM_APP + 2;
pub const WM_HYPERUI_SHOW_SETTINGS: u32 = WM_APP + 3;

/// Load the embedded HyperUI application icon (resource ID 1), falling back to the default app icon.
#[allow(clippy::manual_dangling_ptr)]
pub fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            if let Ok(icon) = LoadIconW(hinst, PCWSTR(1 as *const u16)) {
                if !icon.is_invalid() {
                    return icon;
                }
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

/// Signal an already-running HyperUI instance to quit cleanly.
pub fn signal_existing_quit() -> bool {
    unsafe {
        if let Ok(hwnd) = FindWindowW(HYPERUI_WINDOW_CLASS, PCWSTR::null()) {
            if !hwnd.is_invalid() {
                let _ = PostMessageW(hwnd, WM_HYPERUI_QUIT, WPARAM(0), LPARAM(0));
                return true;
            }
        }
    }
    false
}

/// Signal an already-running HyperUI instance to open its Settings view.
pub fn signal_existing_settings() -> bool {
    unsafe {
        if let Ok(hwnd) = FindWindowW(HYPERUI_WINDOW_CLASS, PCWSTR::null()) {
            if !hwnd.is_invalid() {
                let _ = PostMessageW(hwnd, WM_HYPERUI_SHOW_SETTINGS, WPARAM(0), LPARAM(0));
                return true;
            }
        }
    }
    false
}

/// RAII system tray icon that removes itself on drop.
pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
    active: bool,
}

impl TrayIcon {
    pub fn install(hwnd: HWND, tooltip: &str) -> Self {
        let id = 1u32;
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: id,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_HYPERUI_TRAY,
            hIcon: load_app_icon(),
            ..Default::default()
        };
        let wide: Vec<u16> = tooltip.encode_utf16().take(127).collect();
        for (i, ch) in wide.into_iter().enumerate() {
            nid.szTip[i] = ch;
        }
        let active = unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() };
        Self { hwnd, id, active }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.active {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: self.id,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.active = false;
        }
    }
}
