//! WASAPI master audio control, system theme detection, and power actions.

use windows::core::w;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Shutdown::LockWorkStation;

#[derive(Debug, Clone, Copy, Default)]
pub struct AudioState {
    pub volume_percent: u8,
    pub muted: bool,
}

fn default_endpoint_volume() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        device
            .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
            .ok()
    }
}

pub fn get_audio_state() -> AudioState {
    let Some(vol) = default_endpoint_volume() else {
        return AudioState::default();
    };
    unsafe {
        let scalar = vol.GetMasterVolumeLevelScalar().unwrap_or(0.5);
        let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        AudioState {
            volume_percent: (scalar.clamp(0.0, 1.0) * 100.0).round() as u8,
            muted,
        }
    }
}

pub fn set_volume_percent(percent: u8) {
    if let Some(vol) = default_endpoint_volume() {
        let scalar = (percent.min(100) as f32) / 100.0;
        unsafe {
            let _ = vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null());
        }
    }
}

pub fn toggle_mute() {
    if let Some(vol) = default_endpoint_volume() {
        unsafe {
            let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let _ = vol.SetMute(!muted, std::ptr::null());
        }
    }
}

/// Detect whether Windows is currently using Dark Mode (`AppsUseLightTheme == 0`).
pub fn system_prefers_dark() -> bool {
    let mut val: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut val as *mut u32).cast()),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        val == 0
    } else {
        true
    }
}

pub fn lock_workstation() {
    unsafe {
        let _ = LockWorkStation();
    }
}
