//! Glass surface rasterization and native Win32 layered overlay host for HyperUI.

pub mod canvas;
mod font;
pub mod scene;

#[cfg(windows)]
mod win_bar;

use hyper_core::Settings;

/// Launch the floating glass bar shell on Windows.
///
/// On non-Windows targets this renders a single off-screen validation frame
/// and exits cleanly so workspace builds and tests remain portable.
pub fn run_floating_bar(settings: Settings, try_mode: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_bar::run(settings, try_mode)
    }
    #[cfg(not(windows))]
    {
        let mut state = hyper_core::ShellState::new(&settings);
        state.try_mode = try_mode;
        let layout = hyper_core::BarLayout::compute(1280.0, &settings, &state);
        let palette = hyper_shapes::GlassPalette::from_seed(settings.theme.mode.into(), None);
        let mut canvas = canvas::GlassCanvas::new(
            layout.canvas_width.ceil() as u32,
            layout.canvas_height.ceil() as u32,
        );
        scene::render_bar_scene(&mut canvas, &layout, &state, &palette);
        tracing::info!(
            width = canvas.width(),
            height = canvas.height(),
            "Rendered off-screen HyperUI validation frame (non-Windows target)"
        );
        Ok(())
    }
}
