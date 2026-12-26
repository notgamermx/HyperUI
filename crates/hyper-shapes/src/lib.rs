//! Pure-Rust color primitives, wallpaper-adaptive glass palettes, and 2D geometry
//! for HyperUI.
//!
//! This crate has zero platform or graphics dependencies and is fully unit-tested.

mod color;
mod geometry;
mod palette;

pub use color::Rgba;
pub use geometry::{Insets, Point, Rect, Size};
pub use palette::{GlassPalette, ThemeMode};
