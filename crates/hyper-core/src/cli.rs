//! Command-line argument parsing (`--try`, `--top`, `--bottom`, `--theme`, `--version`).

use crate::config::{BarPosition, ThemeSetting};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    /// Run alongside the existing Windows taskbar without hiding or altering it.
    pub try_mode: bool,
    /// Optional override for bar placement.
    pub position_override: Option<BarPosition>,
    /// Optional override for theme mode.
    pub theme_override: Option<ThemeSetting>,
    /// Print version and exit.
    pub show_version: bool,
    /// Print usage and exit.
    pub show_help: bool,
}

impl LaunchOptions {
    pub fn parse<I, S>(args: I) -> Result<Self, String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut opts = Self::default();
        let mut iter = args.into_iter();
        // Skip argv[0].
        let _program = iter.next();

        while let Some(arg) = iter.next() {
            match arg.as_ref() {
                "--try" => opts.try_mode = true,
                "--top" => opts.position_override = Some(BarPosition::Top),
                "--bottom" => opts.position_override = Some(BarPosition::Bottom),
                "--version" | "-V" => opts.show_version = true,
                "--help" | "-h" => opts.show_help = true,
                "--theme" => {
                    let value = iter
                        .next()
                        .ok_or_else(|| "missing value after --theme (dark|light|auto)".to_owned())?;
                    opts.theme_override = Some(match value.as_ref() {
                        "dark" => ThemeSetting::Dark,
                        "light" => ThemeSetting::Light,
                        "auto" => ThemeSetting::Auto,
                        other => {
                            return Err(format!(
                                "unknown theme '{other}' (expected dark, light, or auto)"
                            ))
                        }
                    });
                }
                unknown => return Err(format!("unknown argument '{unknown}'")),
            }
        }

        Ok(opts)
    }

    pub fn usage() -> &'static str {
        "HyperUI — floating glass bar shell for Windows 11\n\n\
         USAGE:\n\
         \thyperui [OPTIONS]\n\n\
         OPTIONS:\n\
         \t--try                  Run safely beside the Windows taskbar (changes nothing)\n\
         \t--top                  Place the floating bar at the top of the screen\n\
         \t--bottom               Place the floating bar at the bottom of the screen\n\
         \t--theme <mode>         Override theme: dark, light, or auto\n\
         \t-V, --version          Print version information\n\
         \t-h, --help             Print this help message"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_try_mode_and_overrides() {
        let opts =
            LaunchOptions::parse(["hyperui", "--try", "--top", "--theme", "light"]).unwrap();
        assert!(opts.try_mode);
        assert_eq!(opts.position_override, Some(BarPosition::Top));
        assert_eq!(opts.theme_override, Some(ThemeSetting::Light));
    }

    #[test]
    fn rejects_unknown_argument() {
        let err = LaunchOptions::parse(["hyperui", "--nope"]).unwrap_err();
        assert!(err.contains("unknown argument"));
    }
}
