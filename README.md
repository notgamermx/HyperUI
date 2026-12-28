<p align="center">
  <img src="docs/assets/logo.png" alt="HyperUI Logo" width="112" />
</p>

<h1 align="center">HyperUI</h1>

<p align="center">
  A clean-room Windows 11 floating liquid-glass shell written in Rust using Direct2D, DirectWrite, DWM, and <code>Windows.UI.Composition</code>.
</p>

<p align="center">
  <img src="docs/assets/demo.gif" alt="HyperUI animated demo" width="880" />
</p>

## Screenshots

| Media Hub & Floating Glass Bar | Workspaces & Active Windows |
| :---: | :---: |
| ![Media Hub](docs/assets/preview-media-hub.png) | ![Workspaces](docs/assets/preview-workspaces.png) |
| **Quick Settings & Live Theme Controls** | **Light Mode & Adaptive Glass** |
| ![Quick Settings](docs/assets/preview-quick-settings.png) | ![Light Mode](docs/assets/preview-light-mode.png) |

## Features

- **Floating liquid-glass bar & AppBar reservation:** Borderless glass capsules for live CPU sparkline telemetry, Wi-Fi/volume/battery/clock status, central morphing pill, running apps dock, Clipboard History button, and RAM/focus ring orb — with native Windows AppBar space reservation so maximized windows stop above the bar, optional edge Auto-hide, and wallpaper-adaptive dark/light/tonal themes.
- **Real DWM Acrylic/Mica blur & spring physics:** Hardware-accelerated Direct2D spring open/close animations paired with Windows 11 DWM backdrop blur (`apply_glass_backdrop`) behind active popups, dock icon hover lift & magnification, and spring-sliding tab indicators.
- **Interactive controls:** Click-and-drag volume sliders on the bar and Quick Settings, mouse-wheel volume control (`±4%` over Status/Center pill/Quick Settings), and middle-click on any dock app icon to close its window.
- **Central morphing pill & Home hub:** Compact live status pill (media playback with album art, focus timer with completion chime & alert banner, or draggable volume slider) that expands into a 4-tab hub (`Dashboard`, `Media`, `Performance`, `Workspaces`) featuring real album art, click-to-seek song progress with `MM:SS` timestamps, radial audio visualizer, inline Quick Tasks (add/check/delete), calendar, and active window management.
- **Start & instant search:** Indexed app launcher (`Alt + Space`) with fuzzy search and built-in math calculator.
- **Live window switcher & clipboard history:** Live DWM thumbnail window switcher (`Ctrl + Shift + Tab`) and native clipboard history picker (`Ctrl + Shift + V`).
- **Quick Settings & 4-tab Settings UI:** Audio volume, power/battery status, theme/surface/accent customization, per-island visibility toggles, and persistent TOML configuration (`%APPDATA%\HyperUI\config.toml`).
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
- `crates/hyperui-win32` — Native Windows 11 integration (window enumeration, native icon & wallpaper extraction, taskbar safety guard, hotkeys, audio, media, clipboard, telemetry, app indexing, system tray)
- `crates/hyperui-app` (`hyperui`) — Main executable, state machine, TOML config, search/calculator/tasks, and UI views

## License

MIT — see [LICENSE](LICENSE).
