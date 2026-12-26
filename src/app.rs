use anyhow::Result;
use tracing::{error, info};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

use crate::{config::Settings, platform, renderer};

pub fn run(settings: Settings) -> Result<()> {
    info!("Creating HyperUI event loop");
    let event_loop = EventLoop::new()?;
    let mut application = HyperUiApp::new(settings);
    event_loop.run_app(&mut application)?;
    info!("HyperUI event loop exited");
    Ok(())
}

struct HyperUiApp {
    settings: Settings,
    window: Option<Window>,
}

impl HyperUiApp {
    fn new(settings: Settings) -> Self {
        Self { settings, window: None }
    }
}

impl ApplicationHandler for HyperUiApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        info!("Creating the main HyperUI window");
        let attributes = Window::default_attributes()
            .with_title(&self.settings.application.name)
            .with_visible(true)
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.settings.window.width,
                self.settings.window.height,
            ));

        match event_loop.create_window(attributes) {
            Ok(window) => {
                platform::initialize_window(&window);
                renderer::on_window_created(window.inner_size());

                // Explicitly show, focus, and request the first frame.
                window.set_visible(true);
                window.focus_window();
                window.request_redraw();

                info!(
                    window_id = ?window.id(),
                    width = window.inner_size().width,
                    height = window.inner_size().height,
                    "HyperUI main window is visible"
                );
                self.window = Some(window);
            }
            Err(error) => {
                error!(%error, "Failed to create the HyperUI main window");
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.as_ref() else {
            return;
        };

        if window.id() != window_id {
            return;
        }

        match event {
            WindowEvent::CloseRequested => {
                info!("HyperUI close requested");
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                renderer::on_resize(size);
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => renderer::draw_placeholder(),
            _ => {}
        }
    }
}
