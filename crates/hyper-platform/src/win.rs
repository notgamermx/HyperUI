//! Win32 implementation of platform queries and taskbar guard.

use crate::{CpuSampler, MonitorBounds};
use hyper_core::{AppEntry, SystemStats};
use hyper_shapes::Rgba;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::{
    Foundation::{BOOL, FILETIME, HWND, LPARAM, POINT, SYSTEMTIME, TRUE},
    Graphics::{
        Dwm::DwmGetColorizationColor,
        Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    },
    System::{
        SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GetForegroundWindow, GetWindowLongW, GetWindowTextLengthW,
        GetWindowTextW, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GWL_EXSTYLE,
        SW_HIDE, SW_RESTORE, SW_SHOW, WS_EX_TOOLWINDOW,
    },
};

pub fn primary_monitor() -> MonitorBounds {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hmon.is_null() {
            return MonitorBounds::default();
        }
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) == 0 {
            return MonitorBounds::default();
        }
        let r = info.rcMonitor;
        let w = info.rcWork;
        MonitorBounds {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            work_x: w.left,
            work_y: w.top,
            work_width: w.right - w.left,
            work_height: w.bottom - w.top,
        }
    }
}

struct EnumContext {
    exclude: usize,
    foreground: usize,
    apps: Vec<AppEntry>,
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut EnumContext);
    let handle = hwnd as usize;
    if handle == ctx.exclude {
        return TRUE;
    }
    if IsWindowVisible(hwnd) == 0 {
        return TRUE;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & WS_EX_TOOLWINDOW) != 0 {
        return TRUE;
    }
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return TRUE;
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
    if copied <= 0 {
        return TRUE;
    }
    let title = String::from_utf16_lossy(&buf[..copied as usize]);
    if title == "Program Manager" || title.trim().is_empty() {
        return TRUE;
    }

    ctx.apps
        .push(AppEntry::new(handle, title, handle == ctx.foreground));
    TRUE
}

pub fn enumerate_apps(exclude_handle: usize) -> Vec<AppEntry> {
    let foreground = unsafe { GetForegroundWindow() as usize };
    let mut ctx = EnumContext {
        exclude: exclude_handle,
        foreground,
        apps: Vec::new(),
    };
    unsafe {
        EnumWindows(
            Some(enum_windows_proc),
            (&mut ctx as *mut EnumContext) as LPARAM,
        );
    }
    ctx.apps.truncate(10);
    ctx.apps
}

pub fn focus_window(handle: usize) {
    if handle == 0 {
        return;
    }
    let hwnd = handle as HWND;
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

pub fn sample_system_stats(sampler: &mut CpuSampler) -> SystemStats {
    let mut cpu_percent = 0u8;
    unsafe {
        let mut idle: FILETIME = zeroed();
        let mut kernel: FILETIME = zeroed();
        let mut user: FILETIME = zeroed();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            let idle_u = filetime_to_u64(idle);
            let kernel_u = filetime_to_u64(kernel);
            let user_u = filetime_to_u64(user);

            if sampler.initialized {
                let d_idle = idle_u.saturating_sub(sampler.prev_idle);
                let d_kernel = kernel_u.saturating_sub(sampler.prev_kernel);
                let d_user = user_u.saturating_sub(sampler.prev_user);
                let total = d_kernel.saturating_add(d_user);
                if total > 0 {
                    let busy = total.saturating_sub(d_idle);
                    cpu_percent = ((busy * 100) / total).min(100) as u8;
                }
            }

            sampler.prev_idle = idle_u;
            sampler.prev_kernel = kernel_u;
            sampler.prev_user = user_u;
            sampler.initialized = true;
        }
    }

    let mut memory_percent = 0u8;
    let mut memory_used_gb = 0.0f32;
    let mut memory_total_gb = 0.0f32;
    unsafe {
        let mut mem: MEMORYSTATUSEX = zeroed();
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            memory_percent = mem.dwMemoryLoad.min(100) as u8;
            let bytes_per_gb = 1024.0_f64 * 1024.0 * 1024.0;
            let total = (mem.ullTotalPhys as f64) / bytes_per_gb;
            let avail = (mem.ullAvailPhys as f64) / bytes_per_gb;
            memory_total_gb = total as f32;
            memory_used_gb = (total - avail).max(0.0) as f32;
        }
    }

    SystemStats {
        cpu_percent,
        memory_percent,
        memory_used_gb,
        memory_total_gb,
    }
}

pub fn local_clock_labels() -> (String, String) {
    let mut st: SYSTEMTIME = unsafe { zeroed() };
    unsafe {
        GetLocalTime(&mut st);
    }
    let months = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let month = months
        .get(st.wMonth.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("DAY");
    let time = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let date = format!("{month} {:02}", st.wDay);
    (time, date)
}

pub fn wallpaper_accent_color() -> Option<Rgba> {
    let mut colorization: u32 = 0;
    let mut opaque: BOOL = 0;
    let hr = unsafe { DwmGetColorizationColor(&mut colorization, &mut opaque) };
    if hr < 0 {
        return None;
    }
    let r = ((colorization >> 16) & 0xFF) as u8;
    let g = ((colorization >> 8) & 0xFF) as u8;
    let b = (colorization & 0xFF) as u8;
    Some(Rgba::from_rgb_u8(r, g, b))
}

pub fn set_taskbar_visible(visible: bool) -> bool {
    let class_name: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(class_name.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return false;
        }
        ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
        true
    }
}
