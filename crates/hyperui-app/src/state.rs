//! Core HyperUI application state, interactive hit targets, and actions.

use std::time::Instant;

use hyperui_anim::{Spring, SpringConfig};
use hyperui_theme::{Point, Rect, SurfaceStyle, ThemeMode, ThemePalette};
use hyperui_win32::apps::AppEntry;
use hyperui_win32::audio::AudioState;
use hyperui_win32::media::{MediaCommand, MediaInfo};
use hyperui_win32::telemetry::TelemetrySnapshot;
use hyperui_win32::windows::AppWindow;

use crate::config::{AppConfig, BarEdge};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    Home,
    Start,
    Switcher,
    Clipboard,
    QuickSettings,
    Settings,
}

#[derive(Debug, Clone)]
pub enum UiAction {
    ToggleOverlay(ActiveOverlay),
    ActivateWindow(isize),
    LaunchApp(usize),
    CopyClipboardItem(usize),
    Media(MediaCommand),
    ToggleFocusTimer,
    ResetFocusTimer,
    ToggleTodo(usize),
    SetVolume(u8),
    ToggleMute,
    CycleTheme,
    ToggleSurfaceStyle,
    ToggleBarEdge,
    ToggleAutoHide,
    ToggleTelemetry,
    ToggleMediaPill,
    LockWorkstation,
    RestoreTaskbar,
    QuitApp,
}

#[derive(Debug, Clone)]
pub struct HitTarget {
    pub rect: Rect,
    pub action: UiAction,
}

pub struct AppState {
    pub trial_mode: bool,
    pub config: AppConfig,
    pub palette: ThemePalette,
    pub system_dark: bool,

    pub overlay: ActiveOverlay,
    pub overlay_anim: Spring,
    pub pill_expand: Spring,

    pub windows: Vec<AppWindow>,
    pub apps: Vec<AppEntry>,
    pub telemetry: TelemetrySnapshot,
    pub audio: AudioState,
    pub media: MediaInfo,

    pub search_query: String,
    pub clipboard_history: Vec<String>,
    pub switcher_index: usize,

    pub focus_running: bool,
    pub focus_remaining_secs: u32,
    pub last_timer_tick: Instant,

    pub cursor: Point,
    pub hit_targets: Vec<HitTarget>,
    pub should_quit: bool,
}

impl AppState {
    pub fn new(trial_mode: bool) -> Self {
        let config = AppConfig::load();
        let system_dark = hyperui_win32::audio::system_prefers_dark();
        let palette = ThemePalette::build(config.theme, config.surface, system_dark, None);
        let focus_secs = config.focus_minutes.max(1) * 60;

        Self {
            trial_mode,
            config,
            palette,
            system_dark,
            overlay: ActiveOverlay::None,
            overlay_anim: Spring::new(0.0, SpringConfig::pill()),
            pill_expand: Spring::new(0.0, SpringConfig::pill()),
            windows: Vec::new(),
            apps: Vec::new(),
            telemetry: TelemetrySnapshot::default(),
            audio: AudioState::default(),
            media: MediaInfo::default(),
            search_query: String::new(),
            clipboard_history: Vec::new(),
            switcher_index: 0,
            focus_running: false,
            focus_remaining_secs: focus_secs,
            last_timer_tick: Instant::now(),
            cursor: Point::new(-1.0, -1.0),
            hit_targets: Vec::new(),
            should_quit: false,
        }
    }

    pub fn refresh_palette(&mut self) {
        self.system_dark = hyperui_win32::audio::system_prefers_dark();
        self.palette = ThemePalette::build(
            self.config.theme,
            self.config.surface,
            self.system_dark,
            None,
        );
    }

    pub fn set_overlay(&mut self, next: ActiveOverlay) {
        if self.overlay == next {
            self.overlay = ActiveOverlay::None;
        } else {
            self.overlay = next;
        }
        let open = self.overlay != ActiveOverlay::None;
        self.overlay_anim.set_target(if open { 1.0 } else { 0.0 });
        self.pill_expand
            .set_target(if self.overlay == ActiveOverlay::Home {
                1.0
            } else {
                0.0
            });
        if self.overlay == ActiveOverlay::Start {
            self.search_query.clear();
        }
        if self.overlay == ActiveOverlay::Switcher && !self.windows.is_empty() {
            self.switcher_index = 1.min(self.windows.len().saturating_sub(1));
        }
    }

    pub fn record_clipboard(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        if self.clipboard_history.first().map(|s| s.as_str()) == Some(trimmed) {
            return;
        }
        self.clipboard_history.retain(|s| s != trimmed);
        self.clipboard_history.insert(0, trimmed.to_string());
        self.clipboard_history.truncate(24);
    }

    pub fn step_animations(&mut self, dt: f32) -> bool {
        let a = self.overlay_anim.step(dt);
        let b = self.pill_expand.step(dt);

        if self.focus_running && self.last_timer_tick.elapsed().as_secs() >= 1 {
            self.last_timer_tick = Instant::now();
            if self.focus_remaining_secs > 0 {
                self.focus_remaining_secs -= 1;
            } else {
                self.focus_running = false;
            }
        }

        a || b
    }

    pub fn handle_action(&mut self, action: UiAction) {
        match action {
            UiAction::ToggleOverlay(ov) => self.set_overlay(ov),
            UiAction::ActivateWindow(hwnd) => {
                hyperui_win32::windows::activate_window(hwnd);
                self.set_overlay(ActiveOverlay::None);
            }
            UiAction::LaunchApp(idx) => {
                if let Some(app) = self.apps.get(idx) {
                    hyperui_win32::apps::launch_path(&app.path);
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::CopyClipboardItem(idx) => {
                if let Some(item) = self.clipboard_history.get(idx).cloned() {
                    hyperui_win32::clipboard::write_clipboard_text(&item);
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::Media(cmd) => {
                hyperui_win32::media::send_media_command(cmd);
            }
            UiAction::ToggleFocusTimer => {
                self.focus_running = !self.focus_running;
                self.last_timer_tick = Instant::now();
            }
            UiAction::ResetFocusTimer => {
                self.focus_running = false;
                self.focus_remaining_secs = self.config.focus_minutes.max(1) * 60;
            }
            UiAction::ToggleTodo(idx) => {
                if let Some(t) = self.config.todos.get_mut(idx) {
                    t.done = !t.done;
                    self.config.save();
                }
            }
            UiAction::SetVolume(pct) => {
                hyperui_win32::audio::set_volume_percent(pct);
                self.audio.volume_percent = pct;
            }
            UiAction::ToggleMute => {
                hyperui_win32::audio::toggle_mute();
                self.audio = hyperui_win32::audio::get_audio_state();
            }
            UiAction::CycleTheme => {
                self.config.theme = match self.config.theme {
                    ThemeMode::Auto => ThemeMode::Dark,
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Auto,
                };
                self.refresh_palette();
                self.config.save();
            }
            UiAction::ToggleSurfaceStyle => {
                self.config.surface = match self.config.surface {
                    SurfaceStyle::Glass => SurfaceStyle::Tonal,
                    SurfaceStyle::Tonal => SurfaceStyle::Glass,
                };
                self.refresh_palette();
                self.config.save();
            }
            UiAction::ToggleBarEdge => {
                self.config.bar_edge = match self.config.bar_edge {
                    BarEdge::Bottom => BarEdge::Top,
                    BarEdge::Top => BarEdge::Bottom,
                };
                self.config.save();
            }
            UiAction::ToggleAutoHide => {
                self.config.auto_hide = !self.config.auto_hide;
                self.config.save();
            }
            UiAction::ToggleTelemetry => {
                self.config.show_telemetry = !self.config.show_telemetry;
                self.config.save();
            }
            UiAction::ToggleMediaPill => {
                self.config.show_media_pill = !self.config.show_media_pill;
                self.config.save();
            }
            UiAction::LockWorkstation => {
                self.set_overlay(ActiveOverlay::None);
                hyperui_win32::audio::lock_workstation();
            }
            UiAction::RestoreTaskbar => {
                hyperui_win32::taskbar::restore_taskbar();
            }
            UiAction::QuitApp => {
                self.should_quit = true;
            }
        }
    }
}
