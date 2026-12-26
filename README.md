# HyperUI 2.0

A native Windows desktop customization platform, being rebuilt from the ground up in Rust.

> **Status:** Early development. Version 0.1.0 establishes the application bootstrap and the first reusable motion primitive; it is not a complete desktop customization suite.

## Project direction

HyperUI is intended to grow into a modular desktop environment for Windows 10 and 11. The long-term direction includes:

- A native application shell and window lifecycle.
- A rendering abstraction, with a path toward GPU-accelerated Windows rendering.
- Reusable UI components and animation primitives.
- Theme and configuration management.
- Independent modules for a dock, launcher, widgets, wallpaper controls, and music controls.
- Persistent settings and structured diagnostics.

## Current foundation

- **Application:** Rust + `winit` native window bootstrap.
- **Configuration:** TOML.
- **Diagnostics:** `tracing`.
- **Motion:** `hyper-motion`, an independent scalar damped-spring crate.
- **Renderer:** abstraction boundary only; no Direct2D, DirectComposition, DirectX, Vulkan, or OpenGL backend has been selected or implemented.

## Requirements

- Rust stable toolchain (MSRV: 1.80)
- Cargo
- Windows 10 or Windows 11 for the intended desktop target

## Build and run

```powershell
cargo run
```

Run the workspace checks:

```powershell
cargo fmt --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Project layout

```text
crates/
  hyper-motion/    Independent spring solver
src/
  app.rs            Application lifecycle
  config.rs         TOML configuration
  logging.rs        Structured logging
  main.rs           Entry point
  platform/         Platform integration boundary
  renderer/         Rendering abstraction boundary
  modules/          Future desktop modules
config/
  default.toml      Default settings
docs/
  architecture.md   Architecture notes
```

## Development principles

1. Keep core logic independent from desktop features and Windows APIs.
2. Keep platform APIs behind explicit platform modules.
3. Keep rendering replaceable; avoid coupling widgets to a graphics API.
4. Preserve motion continuity when animation targets change.
5. Prefer small, testable milestones.

## License

The repository currently has no selected open-source license. Until a license is added, no general permission to reuse or redistribute its source is granted. The same applies to the `hyper-motion` crate.
