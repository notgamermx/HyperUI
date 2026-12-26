//! Windows platform integration boundary for HyperUI.
//!
//! All Win32 API calls live in this crate so `hyper-core` and `hyper-shapes`
//! remain completely platform-independent.

#[cfg(windows)]
mod win;

use hyper_core::{AppEntry, SystemStats};
use hyper_shapes::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: i32,
    pub work_height: i32,
}

impl Default for MonitorBounds {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            work_x: 0,
            work_y: 0,
            work_width: 1920,
            work_height: 1040,
        }
    }
}

/// Stateful CPU load sampler (computes delta between consecutive readings).
#[derive(Clone, Copy, Debug, Default)]
pub struct CpuSampler {
    #[cfg(windows)]
    prev_idle: u64,
    #[cfg(windows)]
    prev_kernel: u64,
    #[cfg(windows)]
    prev_user: u64,
    #[cfg(windows)]
    initialized: bool,
}

impl CpuSampler {
    pub fn new() -> Self {
        Self::default()
    }
}

/// RAII guard for Windows taskbar visibility.
///
/// In `--try` mode this guard is a complete no-op and never touches the taskbar.
/// If taskbar hiding is explicitly enabled later, dropping the guard always
/// restores the taskbar.
pub struct TaskbarGuard {
    hidden: bool,
}

impl TaskbarGuard {
    pub fn new(try_mode: bool) -> Self {
        if try_mode {
            return Self { hidden: false };
        }
        #[cfg(windows)]
        let hidden = win::set_taskbar_visible(false);
        #[cfg(not(windows))]
        let hidden = false;
        Self { hidden }
    }
}

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        if self.hidden {
            #[cfg(windows)]
            {
                let _ = win::set_taskbar_visible(true);
            }
            self.hidden = false;
        }
    }
}

pub fn primary_monitor() -> MonitorBounds {
    #[cfg(windows)]
    {
        win::primary_monitor()
    }
    #[cfg(not(windows))]
    {
        MonitorBounds::default()
    }
}

pub fn enumerate_apps(exclude_handle: usize) -> Vec<AppEntry> {
    #[cfg(windows)]
    {
        win::enumerate_apps(exclude_handle)
    }
    #[cfg(not(windows))]
    {
        let _ = exclude_handle;
        vec![
            AppEntry::new(1, "Terminal", true),
            AppEntry::new(2, "Editor", false),
        ]
    }
}

pub fn focus_window(handle: usize) {
    #[cfg(windows)]
    win::focus_window(handle);

    #[cfg(not(windows))]
    let _ = handle;
}

pub fn sample_system_stats(sampler: &mut CpuSampler) -> SystemStats {
    #[cfg(windows)]
    {
        win::sample_system_stats(sampler)
    }
    #[cfg(not(windows))]
    {
        let _ = sampler;
        SystemStats {
            cpu_percent: 12,
            memory_percent: 42,
            memory_used_gb: 13.4,
            memory_total_gb: 32.0,
        }
    }
}

pub fn local_clock_labels() -> (String, String) {
    #[cfg(windows)]
    {
        win::local_clock_labels()
    }
    #[cfg(not(windows))]
    {
        ("12:00".to_owned(), "DEC 26".to_owned())
    }
}

pub fn wallpaper_accent_color() -> Option<Rgba> {
    #[cfg(windows)]
    {
        win::wallpaper_accent_color()
    }
    #[cfg(not(windows))]
    {
        Some(Rgba::from_rgb_u8(74, 138, 224))
    }
}
