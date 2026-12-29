//! Native Windows 11 system controls: Wi-Fi & Bluetooth radios (WinRT on MTA),
//! display brightness (WMI), Windows Settings deep links, and sleep/power actions.

use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RadioStatus {
    pub wifi_available: bool,
    pub wifi_on: bool,
    pub bluetooth_available: bool,
    pub bluetooth_on: bool,
}

/// Initialize a background worker thread as COM Multithreaded Apartment (MTA) so WinRT
/// `.get()` calls never deadlock against the UI thread's STA message pump.
pub fn init_mta_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// Query live Wi-Fi and Bluetooth radio states via WinRT `Windows.Devices.Radios`.
/// MUST be called from an MTA background thread (never the STA UI thread!).
pub fn poll_radio_status() -> RadioStatus {
    let mut status = RadioStatus::default();
    let Ok(op) = Radio::GetRadiosAsync() else {
        return status;
    };
    let Ok(radios) = op.get() else {
        return status;
    };
    let count = radios.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else { continue };
        let Ok(kind) = radio.Kind() else { continue };
        let is_on = radio.State().map(|s| s == RadioState::On).unwrap_or(false);
        if kind == RadioKind::WiFi {
            status.wifi_available = true;
            status.wifi_on = is_on;
        } else if kind == RadioKind::Bluetooth {
            status.bluetooth_available = true;
            status.bluetooth_on = is_on;
        }
    }
    status
}

/// Turn Wi-Fi (`RadioKind::WiFi`) on or off asynchronously on an MTA worker thread.
pub fn set_wifi_enabled_async(enable: bool) {
    std::thread::spawn(move || {
        init_mta_thread();
        if !set_radio_state(RadioKind::WiFi, enable) {
            open_uri("ms-settings:network-wifi");
        }
    });
}

/// Turn Bluetooth (`RadioKind::Bluetooth`) on or off asynchronously on an MTA worker thread.
pub fn set_bluetooth_enabled_async(enable: bool) {
    std::thread::spawn(move || {
        init_mta_thread();
        if !set_radio_state(RadioKind::Bluetooth, enable) {
            open_uri("ms-settings:bluetooth");
        }
    });
}

fn set_radio_state(target_kind: RadioKind, enable: bool) -> bool {
    let Ok(op) = Radio::GetRadiosAsync() else {
        return false;
    };
    let Ok(radios) = op.get() else {
        return false;
    };
    let desired = if enable {
        RadioState::On
    } else {
        RadioState::Off
    };
    let mut changed = false;
    let count = radios.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else { continue };
        if radio.Kind().ok() == Some(target_kind) {
            if let Ok(set_op) = radio.SetStateAsync(desired) {
                if set_op.get().is_ok() {
                    changed = true;
                }
            }
        }
    }
    changed
}

/// Read current laptop internal display brightness (0..=100) via WMI.
/// Should be called from a background thread.
pub fn get_brightness_percent() -> Option<u8> {
    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty CurrentBrightness)",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim().parse::<u8>().ok().map(|v| v.min(100))
}

/// Set laptop internal display brightness (0..=100) asynchronously so the UI never blocks.
pub fn set_brightness_percent_async(percent: u8) {
    let pct = percent.min(100);
    std::thread::spawn(move || {
        let cmd = format!(
            "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue | Select-Object -First 1; if ($m) {{ Invoke-CimMethod -InputObject $m -MethodName WmiSetBrightness -Arguments @{{ Timeout = 1; Brightness = {} }} | Out-Null }}",
            pct
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    });
}

/// Open a Windows Settings URI (`ms-settings:network-wifi`, `ms-settings:bluetooth`, `ms-settings:`, etc.) or executable.
pub fn open_uri(uri: &str) {
    let owned = uri.to_string();
    std::thread::spawn(move || {
        let wide = HSTRING::from(owned.as_str());
        unsafe {
            let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let _ = ShellExecuteW(
                HWND::default(),
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            windows::Win32::System::Com::CoUninitialize();
        }
    });
}

/// Put the PC to sleep.
pub fn sleep_workstation() {
    std::thread::spawn(|| {
        let _ = Command::new("rundll32.exe")
            .args(["powrprof.dll,SetSuspendState", "0,1,0"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    });
}
