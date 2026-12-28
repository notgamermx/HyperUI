# Contributing to HyperUI

Thank you for your interest in contributing to **HyperUI**! All contributions — bug reports, feature ideas, UI/animation polish, documentation, and pull requests — are welcome.

## Prerequisites

- **OS:** Windows 11 (x64)
- **Toolchain:** Stable Rust (`rustup`, Edition 2021) with the MSVC target (`x86_64-pc-windows-msvc`) and Visual Studio C++ Build Tools (required for `hyperui-win32`'s native C++ helper)

## Getting Started

1. Fork the repository and clone your fork:
   ```powershell
   git clone https://github.com/notgamermx/HyperUI.git
   cd HyperUI
   ```
2. Run the workspace test suite:
   ```powershell
   cargo test --workspace
   ```
3. Build and test safely alongside the native Windows taskbar using `--try`:
   ```powershell
   cargo run -p hyperui -- --try
   ```
   > **Tip:** `--try` keeps the native Windows taskbar visible and pauses global hotkeys while you iterate. If you ever need to restore the taskbar manually, run `cargo run -p hyperui -- --restore`.

## Workspace Layout

- `crates/hyperui-anim` — Spring dynamics, easing curves, and frame timing
- `crates/hyperui-theme` — Color spaces, dark/light/tonal palettes, wallpaper accent sampling, and geometry
- `crates/hyperui-render` — Direct2D/DirectWrite canvas, DWM live thumbnails, and layered host rendering
- `crates/hyperui-win32` — Win32 APIs & C++ helper (window enumeration, icons, taskbar guard, audio, media, clipboard, telemetry, tray)
- `crates/hyperui-app` — Main binary, state machine, TOML config, search/calculator, and views

## Pull Request Guidelines

- Keep changes focused and modular.
- Format code with `cargo fmt --all` and ensure `cargo test --workspace` passes cleanly with zero warnings.
- Include screenshots or a short recording for visual or animation changes.
- Respect the project's [Code of Conduct](CODE_OF_CONDUCT.md) and clean-room MIT licensing.
