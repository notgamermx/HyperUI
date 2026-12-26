# HyperUI

A lightweight, native floating glass bar and desktop shell for Windows 11, written in Rust.

> **Status: v0.2, early.** HyperUI runs a native Win32 floating bar of glass islands with a morphing central pill, wallpaper-adaptive colors, spring physics, and zero-CPU idle sleeping. By default it runs safely beside your Windows taskbar (`--try` / `safe_try_mode = true`) and changes nothing.

## Highlights

- **Floating glass islands:** Separate translucent islands for running apps, the central interactive pill, live CPU/RAM meters, and clock/date — horizontally centered with transparent, click-through gaps between them.
- **Morphing central pill:** Displays active window status and smoothly expands on click into a floating Home panel using closed-form damped springs (`hyper-motion`).
- **Wallpaper-adaptive glass:** Reads Windows DWM colorization to tint dark and light glass surfaces automatically (`theme.mode = "auto"`).
- **Zero-frame idle loop:** Sleeps in Win32 `GetMessageW` between events; the 60 Hz animation timer runs only while springs are moving.
- **Safe by default (`--try`):** Runs above the existing Windows taskbar without hiding or modifying it, and includes an RAII `TaskbarGuard` for future shell replacement mode.

## Workspace layout

```text
crates/
  hyper-motion/     Closed-form scalar spring solver (zero dependencies)
  hyper-shapes/     RGBA blending, wallpaper-adaptive glass palettes, 2D geometry
  hyper-core/       Settings, CLI flags, island layout, hit-testing, pill state (unit-tested)
  hyper-platform/   Win32 monitors, running windows, CPU/RAM, local clock, DWM color, taskbar guard
  hyper-compose/    Anti-aliased SDF glass rasterizer + native Win32 layered overlay bar
src/
  main.rs           Shell entry point & CLI dispatch
  logging.rs        Structured tracing setup
config/
  default.toml      Default bar, theme, island, and motion settings
docs/
  architecture.md   Architecture and crate boundaries
```

## Build and run

Requires Rust stable (MSRV 1.80) on Windows 11 x64:

```powershell
# Run safely alongside the Windows taskbar
cargo run -- --try

# Try top placement or a specific theme
cargo run -- --try --top --theme light
```

Right-click any island to exit cleanly.

Run workspace checks:

```powershell
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## License

The repository currently has no selected open-source license. Until a license is added, no general permission to reuse or redistribute its source is granted.
