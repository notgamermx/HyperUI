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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Islands,
    Shortcuts,
}

impl SettingsTab {
    pub const ALL: [Self; 4] = [
        Self::General,
        Self::Appearance,
        Self::Islands,
        Self::Shortcuts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Islands => "Islands",
            Self::Shortcuts => "Shortcuts",
        }
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    ToggleOverlay(ActiveOverlay),
    SelectSettingsTab(SettingsTab),
    ActivateWindow(isize),
    LaunchApp(usize),
    CopyClipboardItem(usize),
    Media(MediaCommand),
    ToggleFocusTimer,
    ResetFocusTimer,
    AdjustFocusMinutes(i32),
    ToggleTodo(usize),
    SetVolume(u8),
    ToggleMute,
    CycleTheme,
    ToggleSurfaceStyle,
    CycleAccentPreset,
    AdjustGlassOpacity(i8),
    ToggleBarEdge,
    ToggleAutoHide,
    ToggleClock24h,
    ToggleShowSeconds,
    ToggleLaunchOnStartup,
    ToggleAppsIsland,
    ToggleSwitcherBtn,
    ToggleClipboardBtn,
    ToggleTelemetry,
    ToggleMediaPill,
    ToggleClockDate,
    ToggleHotkeys,
    ResetDefaults,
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
    pub settings_tab: SettingsTab,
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
        let mut config = AppConfig::load();
        config.launch_on_startup = hyperui_win32::startup::is_startup_enabled();
        let system_dark = hyperui_win32::audio::system_prefers_dark();
        let palette = build_palette(&config, system_dark);
        let focus_secs = config.focus_minutes.max(1) * 60;

        Self {
            trial_mode,
            config,
            palette,
            system_dark,
            overlay: ActiveOverlay::None,
            settings_tab: SettingsTab::General,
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
        self.palette = build_palette(&self.config, self.system_dark);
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
            UiAction::SelectSettingsTab(tab) => {
                self.settings_tab = tab;
            }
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
            UiAction::AdjustFocusMinutes(delta) => {
                let next = (self.config.focus_minutes as i32 + delta).clamp(5, 90) as u32;
                self.config.focus_minutes = next;
                if !self.focus_running {
                    self.focus_remaining_secs = next * 60;
                }
                self.config.save();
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
            UiAction::CycleAccentPreset => {
                self.config.accent_preset = self.config.accent_preset.next();
                self.refresh_palette();
                self.config.save();
            }
            UiAction::AdjustGlassOpacity(delta) => {
                let next = (self.config.glass_opacity as i16 + delta as i16).clamp(50, 100) as u8;
                self.config.glass_opacity = next;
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
            UiAction::ToggleClock24h => {
                self.config.clock_24h = !self.config.clock_24h;
                self.config.save();
            }
            UiAction::ToggleShowSeconds => {
                self.config.show_seconds = !self.config.show_seconds;
                self.config.save();
            }
            UiAction::ToggleLaunchOnStartup => {
                let target = !self.config.launch_on_startup;
                if hyperui_win32::startup::set_startup_enabled(target) {
                    self.config.launch_on_startup = target;
                    self.config.save();
                }
            }
            UiAction::ToggleAppsIsland => {
                self.config.show_apps_island = !self.config.show_apps_island;
                self.config.save();
            }
            UiAction::ToggleSwitcherBtn => {
                self.config.show_switcher_btn = !self.config.show_switcher_btn;
                self.config.save();
            }
            UiAction::ToggleClipboardBtn => {
                self.config.show_clipboard_btn = !self.config.show_clipboard_btn;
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
            UiAction::ToggleClockDate => {
                self.config.show_clock_date = !self.config.show_clock_date;
                self.config.save();
            }
            UiAction::ToggleHotkeys => {
                self.config.hotkeys_enabled = !self.config.hotkeys_enabled;
                self.config.save();
            }
            UiAction::ResetDefaults => {
                let todos = self.config.todos.clone();
                let stash = self.config.stash.clone();
                let startup = self.config.launch_on_startup;
                self.config = AppConfig {
                    todos,
                    stash,
                    launch_on_startup: startup,
                    ..AppConfig::default()
                };
                if !self.focus_running {
                    self.focus_remaining_secs = self.config.focus_minutes * 60;
                }
                self.refresh_palette();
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

fn build_palette(config: &AppConfig, system_dark: bool) -> ThemePalette {
    let mut palette = ThemePalette::build(
        config.theme,
        config.surface,
        system_dark,
        Some(config.accent_preset.color()),
    );
    let alpha = (config.glass_opacity.clamp(50, 100) as f32) / 100.0;
    palette.surface_bg = palette.surface_bg.with_alpha(alpha);
    palette.surface_elevated = palette
        .surface_elevated
        .with_alpha((alpha + 0.12).min(0.98));
    palette
}
