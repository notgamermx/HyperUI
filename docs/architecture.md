# HyperUI Architecture

HyperUI is structured as a modular Rust workspace inspired by native Windows 11 compositor shells: pure logic and layout stay completely independent of Win32, while platform integration and layered glass rendering live in dedicated crates.

## Design rules

1. **The taskbar is always safe.** `--try` mode (enabled by default in `config/default.toml`) never touches the Windows taskbar. Any future taskbar hiding goes through `hyper_platform::TaskbarGuard`, which unconditionally restores `Shell_TrayWnd` on drop.
2. **Sleep when idle.** The shell blocks in Win32 `GetMessageW`. The animation timer only runs while `hyper-motion` springs are active, and stops as soon as they settle.
3. **Pure logic lives in `hyper-core` and `hyper-shapes`.** Everything that does not require Windows (layout, hit-testing, pill state, palette generation, config/CLI parsing) is pure Rust and unit-tested.
4. **No injection or system file changes.** HyperUI uses documented Win32/DWM APIs only.

## Crates

| Crate | Responsibility | Windows APIs? |
|---|---|---|
| `hyper-motion` | Frame-rate-independent closed-form damped springs | No |
| `hyper-shapes` | Premultiplied BGRA color blending, wallpaper-adaptive `GlassPalette`, `Rect`/`Point` geometry | No |
| `hyper-core` | TOML `Settings`, `LaunchOptions` CLI, centered floating `BarLayout`, `ShellState` | No |
| `hyper-platform` | Primary monitor bounds, visible window enumeration, CPU/RAM stats, local clock, DWM accent color, `TaskbarGuard` | Yes (`windows-sys`) |
| `hyper-compose` | Anti-aliased SDF glass rasterizer (`GlassCanvas`), HUD scene renderer, native Win32 `WS_EX_LAYERED` overlay host | Yes (`windows-sys`) |
| `hyperui` (root) | CLI dispatch, logging, and wiring `hyper-core` + `hyper-compose` | No |

## Planned milestones

1. **v0.2 (current):** Multi-crate workspace, floating glass bar with modular islands (`apps`, `pill`, `stats`, `clock`), spring-animated Home panel, wallpaper-adaptive palette, and safe `--try` mode.
2. **v0.3:** DirectComposition / DWM live-backdrop glass backend, multi-monitor support, app icons + live DWM window thumbnails, and drag-to-reorder islands.
3. **v0.4:** Pill modules (media controls, timer, clipboard stash, notifications) and Start/search launcher.
4. **v0.5:** Quick settings panel, Alt+Tab live window switcher, and in-app settings UI.
