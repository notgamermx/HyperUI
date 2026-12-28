<p align="center">
  <img src="docs/assets/logo.png" alt="HyperUI logo" width="112" />
</p>

<h1 align="center">HyperUI</h1>

<p align="center">
  A native Windows 11 desktop shell with a floating liquid-glass interface.
</p>

<p align="center">
  <img src="docs/assets/demo.gif" alt="HyperUI animated demo" width="880" />
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="SECURITY.md">Security</a>
</p>

HyperUI is an experimental, native Windows desktop environment built in Rust. It combines a floating system bar, interactive status surfaces, window and workspace tools, and configurable glass styling. The project uses Windows APIs and native rendering technologies rather than a web-based desktop UI.

> **Platform:** Windows 11 (x64). HyperUI is under active development; features and behavior may change between releases.

## Preview

| Media hub and floating bar | Workspaces and active windows |
|:---:|:---:|
| ![Media hub](docs/assets/preview-media-hub.png) | ![Workspaces](docs/assets/preview-workspaces.png) |
| **Quick settings and theme controls** | **Light mode and adaptive glass** |
| ![Quick settings](docs/assets/preview-quick-settings.png) | ![Light mode](docs/assets/preview-light-mode.png) |

## Features

- **Floating glass bar:** A borderless desktop bar with system status, CPU telemetry, battery, Wi-Fi, volume, clock, running apps, and a central interactive pill.
- **Native desktop integration:** Windows AppBar reservation, optional edge auto-hide, DWM-backed backdrop effects, live window thumbnails, and native window enumeration.
- **Adaptive appearance:** Dark, light, and tonal surfaces with accent customization and wallpaper-aware color sampling.
- **Media and focus hub:** Album artwork, playback progress and seeking, audio visualization, and a focus timer with completion alerts.
- **Window and workspace tools:** Active-window management, a live window switcher, and dock interactions.
- **Quick settings & system controls:** 3×2 control tiles (live Wi-Fi & Bluetooth toggles via WinRT, Airplane/Network, Night Light, Theme, Focus), unified Volume & Screen Brightness sliders, battery status, and Sleep/Lock/Settings/Quit actions.
- **5-tab Settings panel:** `General`, `Appearance`, `Islands`, `System` (Wi-Fi/Bluetooth switches & Windows Settings deep links), and `Shortcuts` with modern pill toggle switches and persistent TOML configuration (`%APPDATA%\HyperUI\config.toml`).
- **Launcher and utilities:** Indexed application search with `Alt + Space`, fuzzy matching, and a built-in calculator.
- **Clipboard history:** A native picker opened with `Ctrl + Shift + V` or the bar's Clipboard button.
- **Safe trial mode:** Run with `--try` to test alongside the native Windows taskbar.

## Getting started

### Requirements

- Windows 11, 64-bit
- Stable Rust toolchain (Rust 2021 edition)
- Rust target: `x86_64-pc-windows-msvc`
- Visual Studio C++ Build Tools / MSVC toolchain
- Windows SDK compatible with the installed toolchain

### Build from source

1. Install [Rust](https://www.rust-lang.org/tools/install) and the Visual Studio C++ Build Tools.
2. Clone the repository:

   ```powershell
   git clone https://github.com/notgamermx/HyperUI.git
   cd HyperUI
   ```

3. Build the workspace:

   ```powershell
   cargo build --workspace
   ```

4. Run the application in safe trial mode:

   ```powershell
   cargo run -p hyperui -- --try
   ```

The executable is produced by the `hyperui` package. A prebuilt installer or binary is not assumed to be available; check the [Releases](https://github.com/notgamermx/HyperUI/releases) page for published builds.

### Runtime commands

Run these from the directory containing `hyperui.exe`:

```powershell
# Test alongside the native Windows taskbar
.\hyperui.exe --try

# Launch normally
.\hyperui.exe

# Quit HyperUI or restore the native taskbar
.\hyperui.exe --quit
.\hyperui.exe --restore
```

Use `--try` when evaluating changes. It is designed to keep the native taskbar visible and avoid installing global key hooks during trial use.

## Architecture

HyperUI is organized as a Cargo workspace:

| Crate | Responsibility |
|---|---|
| `hyperui-anim` | Spring dynamics, easing curves, and idle-aware frame timing |
| `hyperui-theme` | Color spaces, theme palettes, wallpaper accent sampling, and layout geometry |
| `hyperui-render` | Direct2D/DirectWrite rendering, DWM effects, live thumbnails, and host surfaces |
| `hyperui-win32` | Windows integration: AppBar, windows, icons, taskbar guard, hotkeys, audio, Wi-Fi/Bluetooth radios, brightness, media, clipboard, telemetry, app indexing, and tray |
| `hyperui` | Application entry point, state management, TOML configuration, search, calculator, tasks, and views |

The interface is implemented in Rust and integrates with Windows through native APIs, including Direct2D, DirectWrite, DWM, and Windows.UI.Composition.

## Development checks

Before opening a pull request, run:

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo build --workspace
```

For contribution requirements and review expectations, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Roadmap and feedback

HyperUI is evolving. Bug reports, reproducible issues, thoughtful feature proposals, and implementation improvements are welcome. Before opening an issue, check existing issues to avoid duplicates and include your Windows version, steps to reproduce, and relevant logs or screenshots.

- [Report a bug or request a feature](https://github.com/notgamermx/HyperUI/issues)
- [View releases](https://github.com/notgamermx/HyperUI/releases)
- [Read the security policy](SECURITY.md)

## Community

Participation is subject to the [Code of Conduct](CODE_OF_CONDUCT.md). Contributions are governed by the project's [contribution guidelines](CONTRIBUTING.md).

## License

HyperUI is released under the [MIT License](LICENSE). See the license file for the exact terms.
