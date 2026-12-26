# HyperUI

A floating glass bar, home panel, Start menu, Quick Settings, and live Alt+Tab window switcher for Windows 11, written in Rust and drawn directly by the Windows Compositor.

Based on [Smooth](https://github.com/fursonek/smooth) (GPL-3.0 / MIT-or-Apache-2.0).

## Highlights

- **Floating glass bar:** Real Windows 11 `Windows.UI.Composition` blurred glass islands (apps, date & weather, RAM, CPU, disks, network, AI limits, GitHub activity, screen time, wallpaper) with wallpaper-adaptive colors, dark & light themes, dock magnification, live DWM window previews, and spring physics.
- **Central morphing pill:** Shows live music with a sound wave, timers, notifications, volume, camera/mic status, and expands into the Home panel (media controls, timer, focus mode, clipboard/file stash, to-do list, calendar).
- **Start & search, Alt+Tab, Win+V clipboard, Quick Settings:** Native replacements for the Windows 11 shell UI with Direct2D / DirectWrite (`Segoe UI Variable`) rendering and zero-CPU idle sleeping.
- **Safe trial mode (`--try`):** Run `hyperui.exe --try` to test it beside your existing Windows taskbar without hiding anything or capturing keys.

## Usage

```powershell
# Try safely beside the Windows taskbar (changes nothing)
.\hyperui.exe --try

# Start normally (or open settings if already running)
.\hyperui.exe

# Quit or restore the Windows taskbar
.\hyperui.exe --quit
.\hyperui.exe --restore
```

## Workspace layout

- `crates/motion` — Interruptible springs (MIT OR Apache-2.0)
- `crates/shapes` — Colors, wallpaper palettes, rectangles (MIT OR Apache-2.0)
- `crates/compose` — Windows Compositor glass, shadows, Direct2D/DirectWrite text, live DWM thumbnails (MIT OR Apache-2.0)
- `crates/core` — Platform-independent shell logic, settings, search, parsers (GPL-3.0-only)
- `crates/platform` — Win32/WinRT integration for windows, audio, media, network, notifications, taskbar (GPL-3.0-only)
- `crates/shell` (`hyperui`) — Main shell binary (GPL-3.0-only)

## License

HyperUI is licensed under the [GNU GPL v3.0](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for upstream Smooth attribution.
