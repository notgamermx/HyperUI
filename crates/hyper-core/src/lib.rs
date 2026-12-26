//! Platform-independent shell state, settings, CLI parsing, and floating-bar
//! island layout for HyperUI.
//!
//! Nothing in this crate calls Windows APIs, so all layout, hit-testing,
//! configuration, and pill state transitions can be unit-tested deterministically.

pub mod bar;
pub mod cli;
pub mod config;
pub mod state;

pub use bar::{BarHit, BarLayout, IslandKind, IslandRect};
pub use cli::LaunchOptions;
pub use config::{BarPosition, MotionStyle, Settings, ThemeSetting};
pub use state::{AppEntry, PillMode, ShellState, SystemStats};
