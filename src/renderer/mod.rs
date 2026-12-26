use winit::dpi::PhysicalSize;

/// Renderer boundary. The initial bootstrap intentionally does not select a
/// graphics API; a Windows GPU backend can be added behind this module.
pub fn on_window_created(size: PhysicalSize<u32>) {
    tracing::info!(width = size.width, height = size.height, "Renderer placeholder initialized");
}

pub fn on_resize(size: PhysicalSize<u32>) {
    tracing::debug!(width = size.width, height = size.height, "Window resized");
}

pub fn draw_placeholder() {
    // Rendering backend will be implemented in a later milestone.
}
