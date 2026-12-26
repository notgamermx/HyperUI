use winit::window::Window;

/// Platform integration boundary.
///
/// Keep Win32-specific behavior in this module (or child modules) so the
/// application lifecycle and feature modules do not depend on raw Win32 APIs.
pub fn initialize_window(_window: &Window) {
    #[cfg(target_os = "windows")]
    tracing::debug!("Windows platform integration initialized");

    #[cfg(not(target_os = "windows"))]
    tracing::debug!("Running outside the intended Windows target");
}
