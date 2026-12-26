# HyperUI 2.0

A native Windows desktop customization platform, being rebuilt from the ground up in Rust.

> **Status:** Bootstrap / early development. This repository currently contains the application foundation, not a complete desktop customization suite.

## Project direction

HyperUI is intended to grow into a modular desktop environment for Windows 10 and 11. The long-term direction includes:

- A native application shell and window lifecycle.
- A rendering abstraction, with a path toward GPU-accelerated Windows rendering.
- Reusable UI components and animation primitives.
- Theme and configuration management.
- Independent modules for features such as a dock, launcher, widgets, wallpaper controls, and music controls.
- Persistent settings and structured diagnostics.

The first milestone deliberately focuses on a small, understandable foundation. Features will be added incrementally rather than shipping a large, tightly coupled application.

## Technology

- **Language:** Rust (stable)
- **Windowing:** `winit`
- **Configuration:** TOML
- **Logging:** `tracing` and `tracing-subscriber`

The renderer is intentionally abstracted from the application shell. A dedicated Windows GPU backend can be introduced without making every UI module depend on a graphics API.

## Requirements

- Rust stable toolchain
- Cargo
- Windows 10 or Windows 11 for the intended desktop target

## Build and run

```powershell
cargo run
```

Run checks:

```powershell
cargo fmt --check
cargo check
```

## Project layout

```text
src/
  app.rs          Application lifecycle
  config.rs       TOML configuration and defaults
  logging.rs      Structured logging setup
  main.rs         Entry point
  platform/       Platform-specific integration boundary
  renderer/       Rendering abstraction boundary
  modules/        Future desktop feature modules
config/
  default.toml    Default application settings
docs/
  architecture.md Initial architecture notes
```

## Development principles

1. Keep the core independent from individual desktop features.
2. Keep platform APIs behind explicit platform modules.
3. Keep rendering replaceable; avoid coupling widgets to a specific graphics backend.
4. Make configuration changes safe and predictable.
5. Prefer small, reviewable milestones with working builds.

## License

No license has been selected yet. Until one is added, the source is not granted an open-source license by default.
