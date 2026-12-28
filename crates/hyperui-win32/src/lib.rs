//! Original Windows 11 platform integration layer for HyperUI.

pub mod appbar;
pub mod apps;
pub mod audio;
pub mod clipboard;
pub mod media;
pub mod native;
pub mod startup;
pub mod system;
pub mod taskbar;
pub mod telemetry;
pub mod tray;
pub mod windows;

use ::windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use ::windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

/// Initialize Per-Monitor DPI Awareness v2 and STA COM for the UI thread.
pub fn init_process() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}
