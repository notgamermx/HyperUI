mod app;
mod config;
mod logging;
mod modules;
mod platform;
mod renderer;

use anyhow::Result;

fn main() -> Result<()> {
    logging::init()?;
    tracing::info!("Starting HyperUI 2.0");

    let settings = config::load()?;
    app::run(settings)
}
