//! Windows AppBar (`SHAppBarMessage`) registration so maximized windows reserve space for HyperUI.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
    APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WM_APP, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::windows::primary_monitor;

const APPBAR_CLASS: PCWSTR = w!("HyperUIAppBarSentinel");
pub const WM_HYPERUI_APPBAR: u32 = WM_APP + 20;

static ACTIVE_APPBAR_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppBarEdge {
    Top,
    Bottom,
}

unsafe extern "system" fn appbar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Emergency cleanup called from panic hooks so the desktop work area is never left shrunk.
pub fn emergency_unregister() {
    let raw = ACTIVE_APPBAR_HWND.swap(0, Ordering::SeqCst);
    if raw != 0 {
        let hwnd = HWND(raw as *mut _);
        unsafe {
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                ..Default::default()
            };
            let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// RAII wrapper around a registered Windows AppBar sentinel window.
pub struct AppBar {
    hwnd: HWND,
    registered: bool,
    edge: AppBarEdge,
    height_px: i32,
}

impl AppBar {
    pub fn new() -> Option<Self> {
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(appbar_wnd_proc),
                hInstance: hinst.into(),
                hIcon: crate::tray::load_app_icon(),
                hIconSm: crate::tray::load_app_icon_small(),
                lpszClassName: APPBAR_CLASS,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                APPBAR_CLASS,
                w!("HyperUIAppBar"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                HWND::default(),
                None,
                hinst,
                None,
            )
            .ok()?;

            Some(Self {
                hwnd,
                registered: false,
                edge: AppBarEdge::Bottom,
                height_px: 0,
            })
        }
    }

    /// Register (or update) the reserved screen edge strip so maximized windows stop before HyperUI.
    pub fn reserve(&mut self, edge: AppBarEdge, height_px: i32) {
        let height_px = height_px.max(1);
        let mon = primary_monitor();
        unsafe {
            if !self.registered {
                let mut abd = APPBARDATA {
                    cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                    hWnd: self.hwnd,
                    uCallbackMessage: WM_HYPERUI_APPBAR,
                    ..Default::default()
                };
                if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
                    return;
                }
                self.registered = true;
                ACTIVE_APPBAR_HWND.store(self.hwnd.0 as isize, Ordering::SeqCst);
            }

            let uedge = match edge {
                AppBarEdge::Top => ABE_TOP,
                AppBarEdge::Bottom => ABE_BOTTOM,
            };

            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: self.hwnd,
                uEdge: uedge,
                rc: RECT {
                    left: mon.x,
                    top: mon.y,
                    right: mon.x + mon.width,
                    bottom: mon.y + mon.height,
                },
                ..Default::default()
            };

            match edge {
                AppBarEdge::Bottom => {
                    abd.rc.top = abd.rc.bottom - height_px;
                }
                AppBarEdge::Top => {
                    abd.rc.bottom = abd.rc.top + height_px;
                }
            }

            let _ = SHAppBarMessage(ABM_QUERYPOS, &mut abd);

            match edge {
                AppBarEdge::Bottom => {
                    abd.rc.top = abd.rc.bottom - height_px;
                }
                AppBarEdge::Top => {
                    abd.rc.bottom = abd.rc.top + height_px;
                }
            }

            let _ = SHAppBarMessage(ABM_SETPOS, &mut abd);
            self.edge = edge;
            self.height_px = height_px;
        }
    }

    /// Release the reserved screen space (e.g. when auto-hide is enabled or taskbar is restored).
    pub fn release(&mut self) {
        if !self.registered {
            return;
        }
        unsafe {
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: self.hwnd,
                ..Default::default()
            };
            let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
        }
        self.registered = false;
        ACTIVE_APPBAR_HWND.store(0, Ordering::SeqCst);
    }

    pub fn is_registered(&self) -> bool {
        self.registered
    }
}

impl Drop for AppBar {
    fn drop(&mut self) {
        self.release();
        unsafe {
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
