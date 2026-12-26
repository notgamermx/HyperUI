mod logging;

use anyhow::{anyhow, Result};
use hyper_core::{LaunchOptions, Settings};
use std::{env, path::Path};

fn main() -> Result<()> {
    let options = LaunchOptions::parse(env::args()).map_err(|msg| anyhow!(msg))?;

    if options.show_help {
        println!("{}", LaunchOptions::usage());
        return Ok(());
    }

    if options.show_version {
        println!("HyperUI {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    logging::init()?;

    let mut settings = Settings::load_from_path(Path::new("config/default.toml"))
        .map_err(|msg| anyhow!(msg))?;

    if let Some(pos) = options.position_override {
        settings.bar.position = pos;
    }
    if let Some(theme) = options.theme_override {
        settings.theme.mode = theme;
    }

    let try_mode = options.try_mode || settings.application.safe_try_mode;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        try_mode,
        position = ?settings.bar.position,
        theme = ?settings.theme.mode,
        "Starting HyperUI"
    );

    hyper_compose::run_floating_bar(settings, try_mode).map_err(|msg| anyhow!(msg))
}
