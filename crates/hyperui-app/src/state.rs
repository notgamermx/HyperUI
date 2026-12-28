//! Core HyperUI application state, interactive hit targets, and actions.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use hyperui_anim::{Spring, SpringConfig};
use hyperui_theme::{
    extract_accent_from_rgb, Point, Rect, Rgba, SurfaceStyle, ThemeMode, ThemePalette,
};
use hyperui_win32::apps::AppEntry;
use hyperui_win32::audio::AudioState;
use hyperui_win32::media::{MediaCommand, MediaInfo};
use hyperui_win32::native::IconBitmap;
use hyperui_win32::system::RadioStatus;
use hyperui_win32::telemetry::TelemetrySnapshot;
use hyperui_win32::windows::AppWindow;

use crate::config::{AppConfig, BarEdge, TodoItem};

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
pub enum DashboardTab {
    Dashboard,
    Media,
    Performance,
    Workspaces,
}

impl DashboardTab {
    pub const ALL: [Self; 4] = [
        Self::Dashboard,
        Self::Media,
        Self::Performance,
        Self::Workspaces,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Dashboard => 0,
            Self::Media => 1,
            Self::Performance => 2,
            Self::Workspaces => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Media => "Media",
            Self::Performance => "Performance",
            Self::Workspaces => "Workspaces",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Islands,
    System,
    Shortcuts,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Appearance,
        Self::Islands,
        Self::System,
        Self::Shortcuts,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::General => 0,
            Self::Appearance => 1,
            Self::Islands => 2,
            Self::System => 3,
            Self::Shortcuts => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Islands => "Islands",
            Self::System => "System",
            Self::Shortcuts => "Shortcuts",
        }
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    ToggleOverlay(ActiveOverlay),
    SelectDashboardTab(DashboardTab),
    SelectSettingsTab(SettingsTab),
    ActivateWindow(isize),
    CloseWindow(isize),
    LaunchApp(usize),
    CopyClipboardItem(usize),
    Media(MediaCommand),
    ToggleFocusTimer,
    ResetFocusTimer,
    DismissFocusAlert,
    AdjustFocusMinutes(i32),
    ToggleTodo(usize),
    FocusTodoInput,
    AddTodo,
    DeleteTodo(usize),
    ToggleMute,
    ToggleWifi,
    ToggleBluetooth,
    OpenSystemUri(&'static str),
    SleepWorkstation,
    CycleTheme,
    ToggleSurfaceStyle,
    CycleAccentPreset,
    AdjustGlassOpacity(i8),
    ToggleOverlayAnimations,
    ToggleDockMagnification,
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
    pub taskbar_restored: bool,
    pub username: String,
    pub user_initial: String,
    pub config: AppConfig,
    pub palette: ThemePalette,
    pub system_dark: bool,
    pub wallpaper_accent: Option<Rgba>,

    pub overlay: ActiveOverlay,
    /// Overlay currently being painted (kept alive while closing animation plays out).
    pub rendered_overlay: ActiveOverlay,
    pub dashboard_tab: DashboardTab,
    pub settings_tab: SettingsTab,
    pub overlay_anim: Spring,
    pub pill_expand: Spring,
    pub dash_tab_spring: Spring,
    pub settings_tab_spring: Spring,
    pub bar_reveal: Spring,
    pub auto_hide_shown: bool,
    pub auto_hide_leave_at: Option<Instant>,
    pub dock_hover_springs: HashMap<isize, Spring>,
    pub hovered_dock_index: Option<usize>,
    pub visualizer_phase: f32,

    /// Interactive control hit zones rebuilt every frame for drag/scroll/middle-click.
    pub volume_slider_rects: Vec<Rect>,
    pub volume_scroll_rects: Vec<Rect>,
    pub dock_window_rects: Vec<(Rect, isize)>,
    pub dragging_volume_rect: Option<Rect>,
    pub brightness_slider_rect: Option<Rect>,
    pub dragging_brightness_rect: Option<Rect>,
    pub media_seek_rect: Option<Rect>,
    /// Logical rect of the currently rendered overlay panel (used to sync the DWM blur backdrop).
    pub active_overlay_rect: Option<Rect>,

    pub windows: Vec<AppWindow>,
    pub apps: Vec<AppEntry>,
    pub window_icons: HashMap<isize, Option<IconBitmap>>,
    pub app_icons: HashMap<usize, Option<IconBitmap>>,
    pub telemetry: TelemetrySnapshot,
    pub cpu_history: Vec<f32>,
    pub audio: AudioState,
    pub radios: RadioStatus,
    pub brightness_percent: Option<u8>,
    pub media: MediaInfo,
    pub media_pos_ms: f64,
    pub media_art: Option<(u64, IconBitmap)>,
    pub media_art_key: String,
    pub media_art_seq: u64,

    pub search_query: String,
    pub todo_input: String,
    pub todo_input_active: bool,
    pub clipboard_history: Vec<String>,
    pub switcher_index: usize,
    pub switcher_thumb_slots: Vec<(isize, Rect)>,

    pub focus_running: bool,
    pub focus_remaining_secs: u32,
    pub focus_alert_until: Option<Instant>,
    pub last_timer_tick: Instant,

    pub cursor: Point,
    pub interactive_regions: Vec<Rect>,
    pub hit_targets: Vec<HitTarget>,
    pub should_quit: bool,
}

impl AppState {
    pub fn new(trial_mode: bool) -> Self {
        let mut config = AppConfig::load();
        config.launch_on_startup = hyperui_win32::startup::is_startup_enabled();
        let system_dark = hyperui_win32::audio::system_prefers_dark();
        let wallpaper_accent = hyperui_win32::native::sample_wallpaper_rgb(32, 18)
            .map(|rgb| extract_accent_from_rgb(&rgb));
        let palette = build_palette(&config, system_dark, wallpaper_accent);
        let focus_secs = config.focus_minutes.max(1) * 60;
        let username = std::env::var("USERNAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "User".to_string());
        let user_initial = username
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('U')
            .to_uppercase()
            .to_string();

        Self {
            trial_mode,
            taskbar_restored: trial_mode,
            username,
            user_initial,
            config,
            palette,
            system_dark,
            wallpaper_accent,
            overlay: ActiveOverlay::None,
            rendered_overlay: ActiveOverlay::None,
            dashboard_tab: DashboardTab::Dashboard,
            settings_tab: SettingsTab::General,
            overlay_anim: Spring::new(0.0, SpringConfig::pill()),
            pill_expand: Spring::new(0.0, SpringConfig::pill()),
            dash_tab_spring: Spring::new(0.0, SpringConfig::snappy()),
            settings_tab_spring: Spring::new(0.0, SpringConfig::snappy()),
            bar_reveal: Spring::new(1.0, SpringConfig::snappy()),
            auto_hide_shown: true,
            auto_hide_leave_at: None,
            dock_hover_springs: HashMap::new(),
            hovered_dock_index: None,
            visualizer_phase: 0.0,
            volume_slider_rects: Vec::new(),
            volume_scroll_rects: Vec::new(),
            dock_window_rects: Vec::new(),
            dragging_volume_rect: None,
            brightness_slider_rect: None,
            dragging_brightness_rect: None,
            media_seek_rect: None,
            active_overlay_rect: None,
            windows: Vec::new(),
            apps: Vec::new(),
            window_icons: HashMap::new(),
            app_icons: HashMap::new(),
            telemetry: TelemetrySnapshot::default(),
            cpu_history: vec![
                18.0, 22.0, 20.0, 26.0, 24.0, 31.0, 28.0, 25.0, 34.0, 29.0, 26.0, 22.0, 28.0,
                32.0, 27.0, 24.0, 26.0, 25.0,
            ],
            audio: AudioState::default(),
            radios: RadioStatus::default(),
            brightness_percent: None,
            media: MediaInfo::default(),
            media_pos_ms: 0.0,
            media_art: None,
            media_art_key: String::new(),
            media_art_seq: 1,
            search_query: String::new(),
            todo_input: String::new(),
            todo_input_active: false,
            clipboard_history: Vec::new(),
            switcher_index: 0,
            switcher_thumb_slots: Vec::new(),
            focus_running: false,
            focus_remaining_secs: focus_secs,
            focus_alert_until: None,
            last_timer_tick: Instant::now(),
            cursor: Point::new(-1.0, -1.0),
            interactive_regions: Vec::new(),
            hit_targets: Vec::new(),
            should_quit: false,
        }
    }

    pub fn push_cpu_sample(&mut self, cpu: f32) {
        self.cpu_history.push(cpu.clamp(0.0, 100.0));
        if self.cpu_history.len() > 20 {
            self.cpu_history.remove(0);
        }
    }

    pub fn update_media(&mut self, next: MediaInfo) {
        let track_changed = next.title != self.media.title || next.artist != self.media.artist;
        let drift = (next.position_ms as f64 - self.media_pos_ms).abs();
        if track_changed || !next.is_playing || drift > 1200.0 || next.duration_ms != self.media.duration_ms {
            self.media_pos_ms = next.position_ms as f64;
        }
        self.media = next;

        if self.media.has_session && !self.media.title.is_empty() {
            let key = format!("{}|{}", self.media.title, self.media.artist);
            if key != self.media_art_key {
                self.media_art_key = key;
                self.media_art_seq = self.media_art_seq.wrapping_add(1);
                let cache_id = 0x4000_0000_0000_0000u64 ^ self.media_art_seq;
                self.media_art = hyperui_win32::media::fetch_album_art(160)
                    .map(|bmp| (cache_id, bmp));
            }
        } else {
            self.media_art = None;
            self.media_art_key.clear();
        }
    }

    pub fn seek_media_fraction(&mut self, frac: f32) -> bool {
        if self.media.duration_ms == 0 {
            return false;
        }
        let target_ms =
            (frac.clamp(0.0, 1.0) as f64 * self.media.duration_ms as f64).round() as u64;
        self.media_pos_ms = target_ms as f64;
        self.media.position_ms = target_ms;
        hyperui_win32::media::seek_media_ms(target_ms);
        true
    }

    pub fn is_focus_alert_active(&self) -> bool {
        self.focus_alert_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
    }

    pub fn set_bar_revealed(&mut self, revealed: bool) {
        if self.auto_hide_shown != revealed {
            self.auto_hide_shown = revealed;
            let target = if revealed { 1.0 } else { 0.0 };
            if self.config.overlay_animations {
                self.bar_reveal.set_target(target);
            } else {
                self.bar_reveal.snap(target);
            }
        }
    }

    pub fn refresh_palette(&mut self) {
        self.system_dark = hyperui_win32::audio::system_prefers_dark();
        self.palette = build_palette(&self.config, self.system_dark, self.wallpaper_accent);
    }

    pub fn ensure_window_icon(&mut self, hwnd: isize) -> Option<&IconBitmap> {
        if !self.window_icons.contains_key(&hwnd) {
            if self.window_icons.len() > 64 {
                self.window_icons.clear();
            }
            let icon = hyperui_win32::native::extract_window_icon(hwnd, 48);
            self.window_icons.insert(hwnd, icon);
        }
        self.window_icons.get(&hwnd).and_then(|o| o.as_ref())
    }

    pub fn ensure_app_icon(&mut self, idx: usize) -> Option<&IconBitmap> {
        if !self.app_icons.contains_key(&idx) {
            let icon = self
                .apps
                .get(idx)
                .and_then(|a| hyperui_win32::native::extract_path_icon(&a.path, 48));
            self.app_icons.insert(idx, icon);
        }
        self.app_icons.get(&idx).and_then(|o| o.as_ref())
    }

    pub fn set_overlay(&mut self, next: ActiveOverlay) {
        if self.overlay == next {
            self.overlay = ActiveOverlay::None;
        } else {
            self.overlay = next;
        }
        let open = self.overlay != ActiveOverlay::None;
        if open {
            self.rendered_overlay = self.overlay;
            if self.config.overlay_animations {
                self.overlay_anim.set_target(1.0);
                // Give a subtle upward velocity kick on fresh open for a lively spring feel.
                if self.overlay_anim.value() < 0.1 {
                    self.overlay_anim.add_impulse(2.4);
                }
            } else {
                self.overlay_anim.snap(1.0);
            }
        } else if self.config.overlay_animations {
            self.overlay_anim.set_target(0.0);
        } else {
            self.overlay_anim.snap(0.0);
            self.rendered_overlay = ActiveOverlay::None;
        }

        let pill_target = if self.overlay == ActiveOverlay::Home {
            1.0
        } else {
            0.0
        };
        if self.config.overlay_animations {
            self.pill_expand.set_target(pill_target);
        } else {
            self.pill_expand.snap(pill_target);
        }

        if self.overlay == ActiveOverlay::Start {
            self.search_query.clear();
        }
        if self.overlay != ActiveOverlay::Home {
            self.todo_input_active = false;
        }
        if self.overlay != ActiveOverlay::None && self.config.auto_hide {
            self.auto_hide_leave_at = None;
            self.set_bar_revealed(true);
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

    pub fn set_volume_live(&mut self, pct: u8) -> bool {
        let clamped = pct.min(100);
        if self.audio.muted && clamped > 0 {
            hyperui_win32::audio::toggle_mute();
            self.audio.muted = false;
        }
        if self.audio.volume_percent == clamped {
            return false;
        }
        hyperui_win32::audio::set_volume_percent(clamped);
        self.audio.volume_percent = clamped;
        true
    }

    pub fn adjust_volume_delta(&mut self, delta: i16) -> bool {
        let next = (self.audio.volume_percent as i16 + delta).clamp(0, 100) as u8;
        self.set_volume_live(next)
    }

    pub fn set_brightness_live(&mut self, pct: u8) -> bool {
        let clamped = pct.clamp(5, 100);
        if self.brightness_percent == Some(clamped) {
            return false;
        }
        self.brightness_percent = Some(clamped);
        hyperui_win32::system::set_brightness_percent_async(clamped);
        true
    }

    pub fn dock_hover_level(&self, hwnd: isize) -> f32 {
        if !self.config.dock_magnification {
            return 0.0;
        }
        self.dock_hover_springs
            .get(&hwnd)
            .map(|s| s.value().clamp(0.0, 1.35))
            .unwrap_or(0.0)
    }

    pub fn update_dock_hover_targets(&mut self) {
        if !self.config.dock_magnification {
            self.hovered_dock_index = None;
            return;
        }
        // Identify which dock icon index (if any) is currently hovered.
        let mut hovered_idx = None;
        for (i, (rect, _)) in self.dock_window_rects.iter().enumerate() {
            if rect.contains(self.cursor) {
                hovered_idx = Some(i);
                break;
            }
        }
        self.hovered_dock_index = hovered_idx;

        // Prune stale springs for closed windows.
        let active_hwnds: Vec<isize> = self.dock_window_rects.iter().map(|(_, h)| *h).collect();
        self.dock_hover_springs
            .retain(|k, _| active_hwnds.contains(k));

        for (i, (_, hwnd)) in self.dock_window_rects.iter().enumerate() {
            let target = match hovered_idx {
                Some(h) if h == i => 1.0,
                Some(h) if h.abs_diff(i) == 1 => 0.38,
                Some(h) if h.abs_diff(i) == 2 => 0.12,
                _ => 0.0,
            };
            let spring = self
                .dock_hover_springs
                .entry(*hwnd)
                .or_insert_with(|| Spring::new(0.0, SpringConfig::bouncy()));
            spring.set_target(target);
        }
    }

    /// Step all springs and periodic timers.
    /// Returns `(needs_repaint, needs_host_resize)`.
    pub fn step_animations(&mut self, dt: f32) -> (bool, bool) {
        let a = self.overlay_anim.step(dt);
        let b = self.pill_expand.step(dt);
        let c = self.dash_tab_spring.step(dt);
        let d = self.settings_tab_spring.step(dt);
        let e = self.bar_reveal.step(dt);

        let mut dock_moving = false;
        if self.config.dock_magnification {
            for spring in self.dock_hover_springs.values_mut() {
                if spring.step(dt) {
                    dock_moving = true;
                }
            }
        }

        let mut needs_resize = false;
        if self.overlay == ActiveOverlay::None
            && self.rendered_overlay != ActiveOverlay::None
            && self.overlay_anim.value() <= 0.02
        {
            self.overlay_anim.snap(0.0);
            self.rendered_overlay = ActiveOverlay::None;
            needs_resize = true;
        }

        let mut vis_dirty = false;
        if self.media.is_playing && self.media.duration_ms > 0 {
            self.media_pos_ms =
                (self.media_pos_ms + dt as f64 * 1000.0).min(self.media.duration_ms as f64);
        }
        if self.rendered_overlay == ActiveOverlay::Home
            && (self.media.is_playing || self.dashboard_tab == DashboardTab::Media)
        {
            let speed = if self.media.is_playing { 4.2 } else { 1.1 };
            self.visualizer_phase = (self.visualizer_phase + dt * speed) % std::f32::consts::TAU;
            vis_dirty = true;
        }

        let mut timer_dirty = false;
        if self.focus_running && self.last_timer_tick.elapsed().as_secs() >= 1 {
            self.last_timer_tick = Instant::now();
            if self.focus_remaining_secs > 1 {
                self.focus_remaining_secs -= 1;
                timer_dirty = true;
            } else {
                self.focus_remaining_secs = 0;
                self.focus_running = false;
                self.focus_alert_until = Some(Instant::now() + Duration::from_secs(12));
                hyperui_win32::native::play_notification_sound();
                if self.config.auto_hide {
                    self.auto_hide_leave_at = None;
                    self.set_bar_revealed(true);
                }
                timer_dirty = true;
            }
        }
        if let Some(until) = self.focus_alert_until {
            if Instant::now() >= until {
                self.focus_alert_until = None;
                self.focus_remaining_secs = self.config.focus_minutes.max(1) * 60;
                timer_dirty = true;
            } else {
                // Keep subtle pulse alive while focus-complete alert is showing.
                vis_dirty = true;
            }
        }

        (a || b || c || d || e || dock_moving || vis_dirty || timer_dirty, needs_resize)
    }

    pub fn handle_action(&mut self, action: UiAction) {
        match action {
            UiAction::ToggleOverlay(ov) => self.set_overlay(ov),
            UiAction::SelectDashboardTab(tab) => {
                self.dashboard_tab = tab;
                let idx = tab.index() as f32;
                if self.config.dock_magnification {
                    self.dash_tab_spring.set_target(idx);
                } else {
                    self.dash_tab_spring.snap(idx);
                }
            }
            UiAction::SelectSettingsTab(tab) => {
                self.settings_tab = tab;
                let idx = tab.index() as f32;
                if self.config.dock_magnification {
                    self.settings_tab_spring.set_target(idx);
                } else {
                    self.settings_tab_spring.snap(idx);
                }
            }
            UiAction::ActivateWindow(hwnd) => {
                hyperui_win32::windows::activate_window(hwnd);
                self.set_overlay(ActiveOverlay::None);
            }
            UiAction::CloseWindow(hwnd) => {
                hyperui_win32::windows::close_window(hwnd);
                self.windows.retain(|w| w.hwnd != hwnd);
                self.dock_hover_springs.remove(&hwnd);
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
                self.focus_alert_until = None;
                if !self.focus_running && self.focus_remaining_secs == 0 {
                    self.focus_remaining_secs = self.config.focus_minutes.max(1) * 60;
                }
                self.focus_running = !self.focus_running;
                self.last_timer_tick = Instant::now();
            }
            UiAction::ResetFocusTimer => {
                self.focus_running = false;
                self.focus_alert_until = None;
                self.focus_remaining_secs = self.config.focus_minutes.max(1) * 60;
            }
            UiAction::DismissFocusAlert => {
                self.focus_alert_until = None;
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
            UiAction::FocusTodoInput => {
                self.todo_input_active = true;
            }
            UiAction::AddTodo => {
                let text = self.todo_input.trim().to_string();
                if !text.is_empty() {
                    self.config.todos.insert(0, TodoItem { text, done: false });
                    self.config.save();
                }
                self.todo_input.clear();
                self.todo_input_active = false;
            }
            UiAction::DeleteTodo(idx) => {
                if idx < self.config.todos.len() {
                    self.config.todos.remove(idx);
                    self.config.save();
                }
            }
            UiAction::ToggleMute => {
                hyperui_win32::audio::toggle_mute();
                self.audio = hyperui_win32::audio::get_audio_state();
            }
            UiAction::ToggleWifi => {
                if self.radios.wifi_available {
                    let target = !self.radios.wifi_on;
                    if hyperui_win32::system::set_wifi_enabled(target) {
                        self.radios.wifi_on = target;
                    } else {
                        hyperui_win32::system::open_uri("ms-settings:network-wifi");
                    }
                } else {
                    hyperui_win32::system::open_uri("ms-settings:network-wifi");
                }
            }
            UiAction::ToggleBluetooth => {
                if self.radios.bluetooth_available {
                    let target = !self.radios.bluetooth_on;
                    if hyperui_win32::system::set_bluetooth_enabled(target) {
                        self.radios.bluetooth_on = target;
                    } else {
                        hyperui_win32::system::open_uri("ms-settings:bluetooth");
                    }
                } else {
                    hyperui_win32::system::open_uri("ms-settings:bluetooth");
                }
            }
            UiAction::OpenSystemUri(uri) => {
                hyperui_win32::system::open_uri(uri);
                self.set_overlay(ActiveOverlay::None);
            }
            UiAction::SleepWorkstation => {
                self.set_overlay(ActiveOverlay::None);
                hyperui_win32::system::sleep_workstation();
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
            UiAction::ToggleOverlayAnimations => {
                self.config.overlay_animations = !self.config.overlay_animations;
                if !self.config.overlay_animations {
                    let target = if self.overlay != ActiveOverlay::None {
                        1.0
                    } else {
                        0.0
                    };
                    self.overlay_anim.snap(target);
                    self.rendered_overlay = self.overlay;
                }
                self.config.save();
            }
            UiAction::ToggleDockMagnification => {
                self.config.dock_magnification = !self.config.dock_magnification;
                if !self.config.dock_magnification {
                    self.dock_hover_springs.clear();
                    self.hovered_dock_index = None;
                    self.dash_tab_spring.snap(self.dashboard_tab.index() as f32);
                    self.settings_tab_spring
                        .snap(self.settings_tab.index() as f32);
                }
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
                if !self.config.auto_hide {
                    self.auto_hide_leave_at = None;
                    self.set_bar_revealed(true);
                }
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
                if self.taskbar_restored {
                    if !self.trial_mode {
                        hyperui_win32::taskbar::hide_taskbar();
                        self.taskbar_restored = false;
                    }
                } else {
                    hyperui_win32::taskbar::restore_taskbar();
                    self.taskbar_restored = true;
                }
            }
            UiAction::QuitApp => {
                self.should_quit = true;
            }
        }
    }
}

fn build_palette(
    config: &AppConfig,
    system_dark: bool,
    wallpaper_accent: Option<Rgba>,
) -> ThemePalette {
    let mut palette = ThemePalette::build(
        config.theme,
        config.surface,
        system_dark,
        Some(config.accent_preset.resolve_color(wallpaper_accent)),
    );
    let alpha = (config.glass_opacity.clamp(50, 100) as f32) / 100.0;
    palette.surface_bg = palette.surface_bg.with_alpha(alpha);
    palette.surface_elevated = palette
        .surface_elevated
        .with_alpha((alpha + 0.14).clamp(0.88, 0.97));
    palette
}
