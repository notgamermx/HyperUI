//! Safe native Windows taskbar hiding and guaranteed restoration.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOW,
};

/// Show all native Windows taskbars (`Shell_TrayWnd` and secondary monitor trays).
pub fn restore_taskbar() {
    set_taskbar_visible(true);
}

/// Hide all native Windows taskbars.
pub fn hide_taskbar() {
    set_taskbar_visible(false);
}

/// Re-hide any native Windows taskbar that Explorer automatically re-showed.
/// Returns `true` if at least one taskbar was visible and had to be hidden again.
pub fn ensure_taskbar_hidden() -> bool {
    let mut rehidden = false;
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !primary.is_invalid() && IsWindowVisible(primary).as_bool() {
                let _ = ShowWindow(primary, SW_HIDE);
                rehidden = true;
            }
        }
        let mut secondary = HWND::default();
        while let Ok(found) = FindWindowExW(
            HWND::default(),
            secondary,
            w!("Shell_SecondaryTrayWnd"),
            PCWSTR::null(),
        ) {
            if found.is_invalid() {
                break;
            }
            if IsWindowVisible(found).as_bool() {
                let _ = ShowWindow(found, SW_HIDE);
                rehidden = true;
            }
            secondary = found;
        }
    }
    rehidden
}

fn set_taskbar_visible(visible: bool) {
    let cmd = if visible { SW_SHOW } else { SW_HIDE };
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            if !primary.is_invalid() {
                let _ = ShowWindow(primary, cmd);
            }
        }
        let mut secondary = HWND::default();
        while let Ok(found) = FindWindowExW(
            HWND::default(),
            secondary,
            w!("Shell_SecondaryTrayWnd"),
            PCWSTR::null(),
        ) {
            if found.is_invalid() {
                break;
            }
            let _ = ShowWindow(found, cmd);
            secondary = found;
        }
    }
}

/// RAII guard that hides the Windows taskbar on creation (unless `trial_mode` is true)
/// and always restores it on drop.
pub struct TaskbarGuard {
    managed: bool,
}

impl TaskbarGuard {
    pub fn acquire(trial_mode: bool) -> Self {
        if !trial_mode {
            hide_taskbar();
        }
        Self {
            managed: !trial_mode,
        }
    }
}

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        if self.managed {
            restore_taskbar();
            self.managed = false;
        }
    }
}
