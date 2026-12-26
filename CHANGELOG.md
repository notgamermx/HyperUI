# Changelog

## 0.2.0 - 2026-12-26

Smooth-inspired floating glass bar milestone for Windows 11.

- Restructure workspace into modular crates: `hyper-motion`, `hyper-shapes`, `hyper-core`, `hyper-platform`, and `hyper-compose`.
- Replace the `winit` placeholder window with a native Win32 `WS_EX_LAYERED` floating glass bar that sleeps in `GetMessageW` when idle and passes clicks through gaps between islands.
- Add floating glass islands for running apps, central morphing pill, live CPU/RAM meters, and local clock/date.
- Animate the central pill's Home panel expansion using `hyper-motion` closed-form damped springs.
- Add wallpaper-adaptive dark/light glass palettes sourced from Windows DWM colorization.
- Add `--try` safe mode (enabled by default in `config/default.toml`) so the bar floats cleanly beside the Windows taskbar without hiding or modifying it, plus an RAII `TaskbarGuard`.

## 0.1.0 - 2026-12-26

Initial public development milestone.

- Establish the Rust application bootstrap for Windows.
- Add the independent `hyper-motion` crate.
- Implement closed-form underdamped, critically damped, and overdamped spring transitions.
- Preserve position and velocity when retargeting a spring.
- Add unit tests for solver regimes, time-step partitioning, retargeting, snapping, and input validation.
- Document current renderer limitations and project status.

This release is an early developer foundation, not a finished desktop customization application.
