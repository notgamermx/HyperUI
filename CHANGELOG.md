# Changelog

## 0.1.2 — Tabbed Settings & Customization

- New 4-tab Settings panel (`General`, `Appearance`, `Islands`, `Shortcuts`) with `Reset Defaults`, `Restore Taskbar`, and `Quit` controls.
- Accent color presets (6 themes) with live color swatch and adjustable glass opacity (`50%`–`100%`).
- Clock format (`12-Hour` / `24-Hour`), optional seconds, optional date under clock, Focus Timer duration stepper, and Start with Windows (`HKCU\...\Run`) toggle.
- Per-island visibility toggles (Running Apps Dock, Switcher button, Clipboard button, Central Morphing Pill, System Telemetry) and live global hotkey toggle.

## 0.1.1 — Clean-Room Edition

- Complete from-scratch Rust implementation of HyperUI across five original crates (`hyperui-anim`, `hyperui-theme`, `hyperui-render`, `hyperui-win32`, `hyperui-app`).
- Floating glass bar with running apps, live DWM thumbnails, clock/date, and system telemetry (CPU, RAM, disk, network).
- Central morphing pill and expandable Home panel (media controls, timer/focus, to-do list, calendar, stash).
- Start menu & fuzzy app launcher with inline calculator.
- Live Alt+Tab window switcher and Win+V clipboard history overlay.
- Quick Settings panel, persistent TOML settings, system tray integration, and safe `--try` / `--restore` / `--quit` CLI modes.
- Relicense under MIT with zero third-party shell code dependencies.
