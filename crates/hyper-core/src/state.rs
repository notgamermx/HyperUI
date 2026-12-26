//! Runtime state and spring-driven motion channels for HyperUI.

use crate::{
    bar::BarHit,
    config::{MotionStyle, Settings},
};
use hyper_motion::{Spring, SpringConfig};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppEntry {
    pub handle: usize,
    pub title: String,
    pub is_active: bool,
    pub wants_attention: bool,
}

impl AppEntry {
    pub fn new(handle: usize, title: impl Into<String>, is_active: bool) -> Self {
        Self {
            handle,
            title: title.into(),
            is_active,
            wants_attention: false,
        }
    }

    /// Short monogram label rendered inside the glass app chip.
    pub fn monogram(&self) -> String {
        let mut chars = self
            .title
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(2);
        let first = chars.next().unwrap_or('A').to_ascii_uppercase();
        match chars.next() {
            Some(second) => format!("{first}{}", second.to_ascii_lowercase()),
            None => first.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemStats {
    pub cpu_percent: u8,
    pub memory_percent: u8,
    pub memory_used_gb: f32,
    pub memory_total_gb: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PillMode {
    #[default]
    Idle,
    ExpandedHome,
}

pub struct ShellState {
    pub apps: Vec<AppEntry>,
    pub stats: SystemStats,
    pub time_label: String,
    pub date_label: String,
    pub pill_mode: PillMode,
    pub hovered: BarHit,
    pub try_mode: bool,
    pill_spring: Spring,
    hover_spring: Spring,
    motion_style: MotionStyle,
}

impl ShellState {
    pub fn new(settings: &Settings) -> Self {
        let spring_cfg = spring_config_for(settings.motion.style);
        let pill_spring =
            Spring::new(0.0, 0.0, spring_cfg).expect("built-in spring config is valid");
        let hover_spring =
            Spring::new(0.0, 0.0, spring_cfg).expect("built-in spring config is valid");

        Self {
            apps: Vec::new(),
            stats: SystemStats::default(),
            time_label: "12:00".to_owned(),
            date_label: "HYPERUI".to_owned(),
            pill_mode: PillMode::Idle,
            hovered: BarHit::Empty,
            try_mode: settings.application.safe_try_mode,
            pill_spring,
            hover_spring,
            motion_style: settings.motion.style,
        }
    }

    pub fn toggle_pill(&mut self) {
        self.pill_mode = match self.pill_mode {
            PillMode::Idle => PillMode::ExpandedHome,
            PillMode::ExpandedHome => PillMode::Idle,
        };
        let target = match self.pill_mode {
            PillMode::Idle => 0.0,
            PillMode::ExpandedHome => 1.0,
        };
        if self.motion_style == MotionStyle::Instant {
            let _ = self.pill_spring.snap_to(target);
        } else {
            let _ = self.pill_spring.set_target(target);
        }
    }

    pub fn collapse_pill(&mut self) {
        if self.pill_mode != PillMode::Idle {
            self.toggle_pill();
        }
    }

    pub fn set_hover(&mut self, hit: BarHit) {
        if self.hovered != hit {
            self.hovered = hit;
            let target = if hit == BarHit::Empty { 0.0 } else { 1.0 };
            if self.motion_style == MotionStyle::Instant {
                let _ = self.hover_spring.snap_to(target);
            } else {
                let _ = self.hover_spring.set_target(target);
            }
        }
    }

    /// Advance all active springs by `dt_seconds`. Returns `true` if any spring is
    /// still moving and another animation frame should be scheduled.
    pub fn advance_motion(&mut self, dt_seconds: f64) -> bool {
        let dt = dt_seconds.clamp(0.0, 0.1);
        let _ = self.pill_spring.advance(dt);
        let _ = self.hover_spring.advance(dt);
        self.is_animating()
    }

    pub fn is_animating(&self) -> bool {
        !self.pill_spring.is_settled(1.0e-3, 1.0e-2)
            || !self.hover_spring.is_settled(1.0e-3, 1.0e-2)
    }

    pub fn pill_expand_progress(&self) -> f32 {
        self.pill_spring.state().position as f32
    }

    pub fn hover_intensity(&self) -> f32 {
        self.hover_spring.state().position.clamp(0.0, 1.0) as f32
    }
}

fn spring_config_for(style: MotionStyle) -> SpringConfig {
    match style {
        MotionStyle::Spring => SpringConfig::new(22.0, 0.78),
        MotionStyle::Calm => SpringConfig::new(18.0, 1.0),
        MotionStyle::Instant => SpringConfig::new(100.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_toggle_animates_and_settles() {
        let settings = Settings::default();
        let mut state = ShellState::new(&settings);
        assert!(!state.is_animating());

        state.toggle_pill();
        assert_eq!(state.pill_mode, PillMode::ExpandedHome);
        assert!(state.is_animating());

        for _ in 0..180 {
            state.advance_motion(1.0 / 60.0);
        }
        assert!(!state.is_animating());
        assert!((state.pill_expand_progress() - 1.0).abs() < 0.01);
    }

    #[test]
    fn monogram_extracts_clean_two_letter_badge() {
        let app = AppEntry::new(42, "Visual Studio Code", false);
        assert_eq!(app.monogram(), "Vi");
    }
}
