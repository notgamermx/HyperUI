# Changelog

## 0.1.0 - 2026-12-27

Caelestia-inspired visual redesign, optional Glassy install preset, and background auto-hide controls.

- Add **Caelestia** tonal surface style (default) with wallpaper-tinted Material You containers, tinted rims, and accent hover glows, alongside **Glassy** frosted live-blur mode.
- Add **Glassy** as a first-run setup option in the welcome wizard and via CLI (`hyperui.exe --install --glassy`), plus live switching in **Settings → Appearance** and the bar right-click menu.
- Replace the brand mark with HyperUI's new orbital-ring emblem and refine the bar with a tonal clock/date capsule, focused app highlight pill, live media progress bar, and accent-harmonized system gauges.
- Add one-click background auto-hide and Windows taskbar hiding toggles in the welcome wizard, Quick Settings (`Auto-hide` tile), bar right-click menu, and **Settings → Bar**.

## 0.3.0 - 2026-12-26

Full Windows 11 Compositor glass shell powered by Smooth's 6-crate architecture (`motion`, `shapes`, `compose`, `core`, `platform`, `shell`).

- Replace the software DIB prototype with real `Windows.UI.Composition` live-blur glass (`HostBackdropBrush` + Direct2D Gaussian blur & saturation), soft `DropShadow`s, and Direct2D/DirectWrite `Segoe UI Variable` typography.
- Add full floating glass islands (apps with real icons & live DWM previews, date/weather, CPU/RAM/disk/network, AI plan limits, GitHub activity, screen time, wallpaper).
- Add the central morphing pill (music + sound wave, timer, focus mode, stash, to-do list, notifications, calendar, screenshot annotation).
- Add Start & search, live Alt+Tab switcher, Win+V clipboard history, Quick Settings, wallpaper-adaptive dark/light themes, and `--try` safe mode.
- Rebrand binary, metadata, and self-updater to `HyperUI` (`notgamermx/HyperUI` / `hyperui.exe`) under GPL-3.0 with full upstream Smooth attribution.

## 0.2.0 - 2026-12-26

Initial floating bar prototype with modular crates and software SDF glass rendering.

## 0.1.0 - 2026-12-26

Initial Rust application bootstrap and `hyper-motion` spring solver.
