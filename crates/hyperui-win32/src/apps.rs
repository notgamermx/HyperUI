//! Start Menu application indexer and ShellExecute launcher.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Debug, Clone)]
pub struct AppEntry {
    pub name: String,
    pub path: PathBuf,
}

/// Scan standard Windows Start Menu directories for `.lnk` shortcuts.
pub fn scan_start_menu_apps() -> Vec<AppEntry> {
    let mut found: BTreeMap<String, AppEntry> = BTreeMap::new();

    if let Ok(program_data) = std::env::var("ProgramData") {
        let dir = PathBuf::from(program_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        walk_shortcuts(&dir, &mut found, 0);
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        walk_shortcuts(&dir, &mut found, 0);
    }

    found.into_values().collect()
}

fn walk_shortcuts(dir: &Path, out: &mut BTreeMap<String, AppEntry>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_shortcuts(&path, out, depth + 1);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("exe") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let lower = stem.to_ascii_lowercase();
                    if lower.contains("uninstall") || lower.contains("readme") {
                        continue;
                    }
                    let name = stem.to_string();
                    out.entry(lower).or_insert_with(|| AppEntry { name, path });
                }
            }
        }
    }
}

/// Launch a file, shortcut, or URL using the Windows shell without blocking the UI thread.
pub fn launch_path(path: &Path) {
    launch_path_with_args(path, "");
}

/// Launch an executable or shortcut with optional command-line arguments on a non-blocking STA thread.
pub fn launch_path_with_args(path: &Path, args: &str) {
    let owned = path.to_path_buf();
    let owned_args = args.to_string();
    std::thread::spawn(move || {
        let target = HSTRING::from(owned.as_os_str());
        let verb = HSTRING::from("open");
        let params = if owned_args.is_empty() {
            None
        } else {
            Some(HSTRING::from(owned_args.as_str()))
        };
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            ShellExecuteW(
                HWND::default(),
                PCWSTR(verb.as_ptr()),
                PCWSTR(target.as_ptr()),
                params
                    .as_ref()
                    .map(|p| PCWSTR(p.as_ptr()))
                    .unwrap_or(PCWSTR::null()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            windows::Win32::System::Com::CoUninitialize();
        }
    });
}

/// Reveal a shortcut or executable inside Windows File Explorer (`explorer.exe /select,"..."`).
pub fn reveal_in_explorer(path: &Path) {
    let arg = format!("/select,\"{}\"", path.display());
    launch_path_with_args(Path::new("explorer.exe"), &arg);
}
