use anyhow::Result;
use tracing::{info, warn};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

use crate::{config::Settings, platform, renderer};

pub fn run(settings: Settings) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let mut application = HyperUiApp::new(settings);
    event_loop.run_app(&mut application)?;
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

        let attributes = Window::default_attributes()
            .with_title(&self.settings.application.name)
            .with_inner_size(winit::dpi::LogicalSize::new(
                self.settings.window.width,
                self.settings.window.height,
            ));

        match event_loop.create_window(attributes) {
            Ok(window) => {
                platform::initialize_window(&window);
                renderer::on_window_created(window.inner_size());
                info!("HyperUI window created");
                self.window = Some(window);
            }
            Err(error) => {
                warn!(%error, "Unable to create the HyperUI window");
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
                info!("Close requested");
                event_loop.exit();
            }
            WindowEvent::Resized(size) => renderer::on_resize(size),
            WindowEvent::RedrawRequested => renderer::draw_placeholder(),
            _ => {}
        }
    }
}
