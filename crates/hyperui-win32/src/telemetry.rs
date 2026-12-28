//! Live Windows system telemetry: CPU, RAM, disk, battery, and network throughput.

use std::time::Instant;

use windows::core::w;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Debug, Clone, Default)]
pub struct TelemetrySnapshot {
    pub cpu_percent: f32,
    pub ram_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub disk_percent: f32,
    pub disk_free_gb: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
    pub battery_percent: Option<u8>,
    pub on_ac_power: bool,
}

pub struct TelemetrySampler {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    prev_rx: u64,
    prev_tx: u64,
    prev_time: Instant,
    initialized: bool,
}

impl TelemetrySampler {
    pub fn new() -> Self {
        let mut s = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            prev_rx: 0,
            prev_tx: 0,
            prev_time: Instant::now(),
            initialized: false,
        };
        let _ = s.sample();
        s
    }

    pub fn sample(&mut self) -> TelemetrySnapshot {
        let mut snap = TelemetrySnapshot::default();
        let now = Instant::now();
        let elapsed = now.duration_since(self.prev_time).as_secs_f32().max(0.1);
        self.prev_time = now;

        // CPU
        let (idle, kernel, user) = read_cpu_times();
        if self.initialized {
            let d_idle = idle.saturating_sub(self.prev_idle);
            let d_total = kernel
                .saturating_sub(self.prev_kernel)
                .saturating_add(user.saturating_sub(self.prev_user));
            if d_total > 0 {
                let busy = d_total.saturating_sub(d_idle) as f32;
                snap.cpu_percent = ((busy / d_total as f32) * 100.0).clamp(0.0, 100.0);
            }
        }
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;

        // RAM
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        unsafe {
            if GlobalMemoryStatusEx(&mut mem).is_ok() {
                snap.ram_percent = mem.dwMemoryLoad as f32;
                let total = mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                let avail = mem.ullAvailPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                snap.ram_total_gb = total as f32;
                snap.ram_used_gb = (total - avail).max(0.0) as f32;
            }
        }

        // System Drive (C:\)
        let mut free_avail = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        unsafe {
            if GetDiskFreeSpaceExW(
                w!("C:\\"),
                Some(&mut free_avail),
                Some(&mut total_bytes),
                Some(&mut total_free),
            )
            .is_ok()
                && total_bytes > 0
            {
                let used = total_bytes.saturating_sub(total_free);
                snap.disk_percent = ((used as f64 / total_bytes as f64) * 100.0) as f32;
                snap.disk_free_gb = (free_avail as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
            }
        }

        // Battery / Power
        let mut pwr = SYSTEM_POWER_STATUS::default();
        unsafe {
            if GetSystemPowerStatus(&mut pwr).is_ok() {
                snap.on_ac_power = pwr.ACLineStatus == 1;
                if pwr.BatteryLifePercent <= 100 {
                    snap.battery_percent = Some(pwr.BatteryLifePercent);
                }
            }
        }

        // Network
        let (rx, tx) = read_network_bytes();
        if self.initialized {
            let drx = rx.saturating_sub(self.prev_rx) as f32;
            let dtx = tx.saturating_sub(self.prev_tx) as f32;
            snap.net_down_kbps = (drx / 1024.0) / elapsed;
            snap.net_up_kbps = (dtx / 1024.0) / elapsed;
        }
        self.prev_rx = rx;
        self.prev_tx = tx;
        self.initialized = true;

        snap
    }
}

impl Default for TelemetrySampler {
    fn default() -> Self {
        Self::new()
    }
}

fn filetime_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_cpu_times() -> (u64, u64, u64) {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            return (filetime_u64(idle), filetime_u64(kernel), filetime_u64(user));
        }
    }
    (0, 0, 0)
}

fn read_network_bytes() -> (u64, u64) {
    let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return (0, 0);
        }
        let count = (*table_ptr).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);
        let mut rx = 0u64;
        let mut tx = 0u64;
        for row in rows {
            // Skip loopback (type 24) and virtual tunnel interfaces.
            if row.Type == 24 || row.InterfaceAndOperStatusFlags._bitfield & 1 == 0 {
                continue;
            }
            rx = rx.saturating_add(row.InOctets);
            tx = tx.saturating_add(row.OutOctets);
        }
        FreeMibTable(table_ptr.cast());
        (rx, tx)
    }
}
