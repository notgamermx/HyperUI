# HyperUI

A clean-room Windows 11 floating glass shell written in Rust using Direct2D, DirectWrite, DWM, and `Windows.UI.Composition`.

## Features

- **Floating glass bar:** Borderless glass islands for running apps (with live DWM hover previews), clock & date, and live CPU/RAM/disk/network telemetry, with wallpaper-adaptive dark/light and tonal themes.
- **Central morphing pill & Home panel:** Compact live status pill (media playback, timer, volume/status) that expands into a Home panel with media transport controls, countdown timer/focus mode, quick to-do list, calendar, and text/file stash.
- **Start & instant search:** Indexed app launcher with fuzzy search and built-in math calculator.
- **Alt+Tab live switcher & Win+V clipboard:** Live DWM thumbnail window switcher and native clipboard history picker.
- **Quick Settings & Settings UI:** Audio volume, power/battery status, quick system controls, and persistent TOML configuration (`%APPDATA%\HyperUI\config.toml`).
- **Safe trial mode (`--try`):** Test HyperUI alongside the native Windows taskbar without hiding it or installing global key hooks.

## Usage

```powershell
# Safe trial mode beside the native Windows taskbar
.\hyperui.exe --try

# Launch normally
.\hyperui.exe

# Cleanly quit or restore the native Windows taskbar
.\hyperui.exe --quit
.\hyperui.exe --restore
```

## Workspace Structure

- `crates/hyperui-anim` — Spring dynamics, easing curves, and idle-aware frame clock
- `crates/hyperui-theme` — Color spaces, dark/light/tonal themes, wallpaper accent sampling, and layout geometry
- `crates/hyperui-render` — Direct2D/DirectWrite renderer, DWM glass & live thumbnails, and borderless host surfaces
- `crates/hyperui-win32` — Native Windows 11 integration (window enumeration, taskbar safety guard, hotkeys, audio, media, clipboard, telemetry, app indexing, system tray)
- `crates/hyperui-app` (`hyperui`) — Main executable, state machine, TOML config, search/calculator/tasks, and UI views

## License

MIT — see [LICENSE](LICENSE).
