//! Core HyperUI application state, interactive hit targets, and actions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
    DockMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardTab {
    Stash,
    Todo,
    Windows,
}

impl DashboardTab {
    pub const ALL: [Self; 3] = [Self::Stash, Self::Todo, Self::Windows];

    pub fn index(self) -> usize {
        match self {
            Self::Stash => 0,
            Self::Todo => 1,
            Self::Windows => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stash => "Stash",
            Self::Todo => "To-do",
            Self::Windows => "Notifications",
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
    LaunchPath(PathBuf),
    LaunchPathArgs {
        path: PathBuf,
        args: &'static str,
    },
    RevealPath(PathBuf),
    TogglePinTaskbar(PathBuf),
    TogglePinStart(PathBuf),
    DismissStartContext,
    CopyClipboardItem(usize),
    Media(MediaCommand),
    ToggleFocusTimer,
    DismissFocusAlert,
    AdjustFocusMinutes(i32),
    SetFocusMinutes(u32),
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

#[derive(Debug, Clone)]
pub struct CachedIcon {
    pub bitmap: IconBitmap,
    pub tint: Option<Rgba>,
}

#[derive(Debug, Clone)]
pub struct DockContextInfo {
    pub name: String,
    pub path: Option<PathBuf>,
    pub hwnd: Option<isize>,
    pub app_idx: Option<usize>,
    pub anchor_x: f32,
}

#[derive(Debug, Clone)]
pub struct DockOrbTarget {
    pub rect: Rect,
    pub key: u64,
    pub label: String,
    pub hwnd: Option<isize>,
    pub context: Option<DockContextInfo>,
}

#[derive(Debug, Clone)]
pub struct StartCardTarget {
    pub rect: Rect,
    pub app_idx: usize,
}

#[derive(Debug, Clone)]
pub struct StartContextMenu {
    pub app_idx: usize,
    pub anchor: Point,
}

pub struct AppState {
    pub trial_mode: bool,
    pub showcase_mode: bool,
    pub showcase_elapsed: f32,
    showcase_saved_theme: ThemeMode,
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
    pub dock_hover_springs: HashMap<u64, Spring>,
    pub hovered_dock_index: Option<usize>,
    pub visualizer_phase: f32,

    /// Interactive control hit zones rebuilt every frame for drag/scroll/middle-click/right-click.
    pub volume_slider_rects: Vec<Rect>,
    pub volume_scroll_rects: Vec<Rect>,
    pub dock_orb_targets: Vec<DockOrbTarget>,
    pub dock_menu: Option<DockContextInfo>,
    pub start_card_targets: Vec<StartCardTarget>,
    pub start_context_menu: Option<StartContextMenu>,
    pub start_scroll_rect: Option<Rect>,
    pub start_scroll: f32,
    pub start_max_scroll: f32,
    pub dragging_volume_rect: Option<Rect>,
    pub brightness_slider_rect: Option<Rect>,
    pub dragging_brightness_rect: Option<Rect>,
    pub media_seek_rect: Option<Rect>,
    /// Logical rect of the currently rendered overlay panel (used to sync the DWM blur backdrop).
    pub active_overlay_rect: Option<Rect>,

    pub windows: Vec<AppWindow>,
    pub apps: Vec<AppEntry>,
    pub window_icons: HashMap<isize, Option<CachedIcon>>,
    pub app_icons: HashMap<usize, Option<CachedIcon>>,
    pub path_icons: HashMap<PathBuf, Option<CachedIcon>>,
    pub pid_paths: HashMap<u32, Option<PathBuf>>,
    pub telemetry: TelemetrySnapshot,
    pub cpu_history: Vec<f32>,
    pub audio: AudioState,
    pub radios: RadioStatus,
    pub brightness_percent: Option<u8>,
    pub media: MediaInfo,
    pub media_pos_ms: f64,
    pub media_art: Option<(u64, IconBitmap)>,
    pub media_art_key: String,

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
    pub fn new(trial_mode: bool, showcase_mode: bool) -> Self {
        let mut config = AppConfig::load();
        config.launch_on_startup = hyperui_win32::startup::is_startup_enabled();
        if showcase_mode {
            config.overlay_animations = true;
            config.dock_magnification = true;
            if config.todos.is_empty() {
                config.todos = vec![
                    TodoItem {
                        text: "Design review - Small room".to_string(),
                        done: false,
                    },
                    TodoItem {
                        text: "Finalize liquid-glass bar".to_string(),
                        done: false,
                    },
                    TodoItem {
                        text: "Record HyperUI showcase".to_string(),
                        done: true,
                    },
                ];
            }
        }
        let showcase_saved_theme = config.theme;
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

        let (audio, radios, brightness_percent, media, media_pos_ms, clipboard_history) =
            if showcase_mode {
                (
                    AudioState {
                        volume_percent: 72,
                        muted: false,
                    },
                    RadioStatus {
                        wifi_available: true,
                        wifi_on: true,
                        bluetooth_available: true,
                        bluetooth_on: true,
                    },
                    Some(72),
                    MediaInfo {
                        title: "Northern Lights".to_string(),
                        artist: "The Quiet Hours".to_string(),
                        is_playing: true,
                        has_session: true,
                        position_ms: 83_000,
                        duration_ms: 214_000,
                        start_ticks: 0,
                    },
                    83_000.0,
                    vec![
                        "482 913 - Code from Messages".to_string(),
                        "Meet at the north entrance, 13:00".to_string(),
                        "cargo build --release --workspace".to_string(),
                        "rust-lang.org/learn".to_string(),
                    ],
                )
            } else {
                (
                    AudioState::default(),
                    RadioStatus::default(),
                    None,
                    MediaInfo::default(),
                    0.0,
                    Vec::new(),
                )
            };

        Self {
            trial_mode,
            showcase_mode,
            showcase_elapsed: 0.0,
            showcase_saved_theme,
            taskbar_restored: trial_mode,
            username,
            user_initial,
            config,
            palette,
            system_dark,
            wallpaper_accent,
            overlay: ActiveOverlay::None,
            rendered_overlay: ActiveOverlay::None,
            dashboard_tab: DashboardTab::Todo,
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
            dock_orb_targets: Vec::new(),
            dock_menu: None,
            start_card_targets: Vec::new(),
            start_context_menu: None,
            start_scroll_rect: None,
            start_scroll: 0.0,
            start_max_scroll: 0.0,
            dragging_volume_rect: None,
            brightness_slider_rect: None,
            dragging_brightness_rect: None,
            media_seek_rect: None,
            active_overlay_rect: None,
            windows: Vec::new(),
            apps: Vec::new(),
            window_icons: HashMap::new(),
            app_icons: HashMap::new(),
            path_icons: HashMap::new(),
            pid_paths: HashMap::new(),
            telemetry: TelemetrySnapshot::default(),
            cpu_history: vec![
                18.0, 22.0, 20.0, 26.0, 24.0, 31.0, 28.0, 25.0, 34.0, 29.0, 26.0, 22.0, 28.0, 32.0,
                27.0, 24.0, 26.0, 25.0,
            ],
            audio,
            radios,
            brightness_percent,
            media,
            media_pos_ms,
            media_art: None,
            media_art_key: String::new(),
            search_query: String::new(),
            todo_input: String::new(),
            todo_input_active: false,
            clipboard_history,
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

    pub fn apply_bg_media(
        &mut self,
        next: MediaInfo,
        art: Option<(u64, IconBitmap)>,
        art_key: &str,
    ) {
        let track_changed = next.title != self.media.title || next.artist != self.media.artist;
        let drift = (next.position_ms as f64 - self.media_pos_ms).abs();
        if track_changed
            || !next.is_playing
            || drift > 1200.0
            || next.duration_ms != self.media.duration_ms
        {
            self.media_pos_ms = next.position_ms as f64;
        }
        self.media = next;
        if art_key != self.media_art_key {
            self.media_art_key = art_key.to_string();
            self.media_art = art;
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
        std::thread::spawn(move || {
            hyperui_win32::system::init_mta_thread();
            hyperui_win32::media::seek_media_ms(target_ms);
        });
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

    pub fn ensure_window_icon(&mut self, hwnd: isize) -> Option<&CachedIcon> {
        if !self.window_icons.contains_key(&hwnd) {
            if self.window_icons.len() > 64 {
                self.window_icons.clear();
            }
            let cached = hyperui_win32::native::extract_window_icon(hwnd, 48).map(|bitmap| {
                let tint = sample_icon_tint(&bitmap.bgra);
                CachedIcon { bitmap, tint }
            });
            self.window_icons.insert(hwnd, cached);
        }
        self.window_icons.get(&hwnd).and_then(|o| o.as_ref())
    }

    pub fn ensure_app_icon(&mut self, idx: usize) -> Option<&CachedIcon> {
        if !self.app_icons.contains_key(&idx) {
            let cached = self
                .apps
                .get(idx)
                .and_then(|a| hyperui_win32::native::extract_path_icon(&a.path, 48))
                .map(|bitmap| {
                    let tint = sample_icon_tint(&bitmap.bgra);
                    CachedIcon { bitmap, tint }
                });
            self.app_icons.insert(idx, cached);
        }
        self.app_icons.get(&idx).and_then(|o| o.as_ref())
    }

    pub fn ensure_path_icon(&mut self, path: &Path) -> Option<&CachedIcon> {
        if !self.path_icons.contains_key(path) {
            if self.path_icons.len() > 64 {
                self.path_icons.clear();
            }
            let cached = hyperui_win32::native::extract_path_icon(path, 48).map(|bitmap| {
                let tint = sample_icon_tint(&bitmap.bgra);
                CachedIcon { bitmap, tint }
            });
            self.path_icons.insert(path.to_path_buf(), cached);
        }
        self.path_icons.get(path).and_then(|o| o.as_ref())
    }

    pub fn window_exe_path(&mut self, pid: u32) -> Option<PathBuf> {
        if !self.pid_paths.contains_key(&pid) {
            if self.pid_paths.len() > 128 {
                self.pid_paths.clear();
            }
            let path = hyperui_win32::windows::process_image_path(pid);
            self.pid_paths.insert(pid, path);
        }
        self.pid_paths.get(&pid).and_then(|p| p.clone())
    }

    /// Prune stale icon and PID caches when windows close.
    pub fn prune_window_caches(&mut self) {
        self.window_icons
            .retain(|hwnd, _| self.windows.iter().any(|w| w.hwnd == *hwnd));
        self.pid_paths
            .retain(|pid, _| self.windows.iter().any(|w| w.pid == *pid));
    }

    /// Seed default Start and Taskbar pins on first run from installed Start Menu apps.
    pub fn init_default_pins(&mut self) {
        if self.config.pins_initialized {
            return;
        }
        const START_KEYWORDS: [&str; 8] = [
            "file explorer",
            "explorer",
            "chrome",
            "brave",
            "edge",
            "notepad",
            "calculator",
            "terminal",
        ];
        const TASKBAR_KEYWORDS: [&str; 4] = ["snipping", "brave", "chrome", "edge"];

        for kw in START_KEYWORDS {
            if self.config.pinned_start.len() >= 6 {
                break;
            }
            if let Some(app) = self
                .apps
                .iter()
                .find(|a| a.name.to_ascii_lowercase().contains(kw))
            {
                let s = app.path.to_string_lossy().to_string();
                if !self.is_pinned_start(&app.path) {
                    self.config.pinned_start.push(s);
                }
            }
        }
        for app in &self.apps {
            if self.config.pinned_start.len() >= 6 {
                break;
            }
            if !self.is_pinned_start(&app.path) {
                self.config
                    .pinned_start
                    .push(app.path.to_string_lossy().to_string());
            }
        }
        for kw in TASKBAR_KEYWORDS {
            if self.config.pinned_taskbar.len() >= 3 {
                break;
            }
            if let Some(app) = self
                .apps
                .iter()
                .find(|a| a.name.to_ascii_lowercase().contains(kw))
            {
                let s = app.path.to_string_lossy().to_string();
                if !self.is_pinned_taskbar(&app.path) {
                    self.config.pinned_taskbar.push(s);
                }
            }
        }
        self.config.pins_initialized = true;
        if !self.showcase_mode {
            self.config.save();
        }
    }

    pub fn is_pinned_taskbar(&self, path: &Path) -> bool {
        self.config
            .pinned_taskbar
            .iter()
            .any(|p| paths_match_app(Path::new(p), path))
    }

    pub fn is_pinned_start(&self, path: &Path) -> bool {
        self.config
            .pinned_start
            .iter()
            .any(|p| paths_match_app(Path::new(p), path))
    }

    pub fn open_dock_context_menu(&mut self, info: DockContextInfo) {
        self.dock_menu = Some(info);
        self.overlay = ActiveOverlay::DockMenu;
        self.rendered_overlay = ActiveOverlay::DockMenu;
        if self.config.overlay_animations {
            self.overlay_anim.snap(0.35);
            self.overlay_anim.set_target(1.0);
        } else {
            self.overlay_anim.snap(1.0);
        }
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
            self.start_context_menu = None;
            self.start_scroll = 0.0;
        } else {
            self.start_context_menu = None;
        }
        if self.overlay != ActiveOverlay::DockMenu {
            self.dock_menu = None;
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

    pub fn dock_hover_level(&self, key: u64) -> f32 {
        if !self.config.dock_magnification {
            return 0.0;
        }
        self.dock_hover_springs
            .get(&key)
            .map(|s| s.value().clamp(0.0, 1.35))
            .unwrap_or(0.0)
    }

    pub fn update_dock_hover_targets(&mut self) -> bool {
        if !self.config.dock_magnification {
            let changed = self.hovered_dock_index.take().is_some();
            return changed;
        }
        let mut hovered_idx = None;
        for (i, orb) in self.dock_orb_targets.iter().enumerate() {
            if orb.rect.contains(self.cursor) {
                hovered_idx = Some(i);
                break;
            }
        }
        let changed = self.hovered_dock_index != hovered_idx;
        self.hovered_dock_index = hovered_idx;

        self.dock_hover_springs
            .retain(|k, _| self.dock_orb_targets.iter().any(|o| o.key == *k));

        for (i, orb) in self.dock_orb_targets.iter().enumerate() {
            let target = match hovered_idx {
                Some(h) if h == i => 1.0,
                Some(h) if h.abs_diff(i) == 1 => 0.42,
                Some(h) if h.abs_diff(i) == 2 => 0.14,
                _ => 0.0,
            };
            let spring = self
                .dock_hover_springs
                .entry(orb.key)
                .or_insert_with(|| Spring::new(0.0, SpringConfig::bouncy()));
            spring.set_target(target);
        }
        changed
    }

    /// Whether the 60 Hz animation loop needs to keep ticking.
    pub fn has_active_animations(&self) -> bool {
        if self.showcase_mode
            || self.focus_alert_until.is_some()
            || (self.rendered_overlay == ActiveOverlay::Home && self.media.is_playing)
            || !self.overlay_anim.is_settled()
            || !self.pill_expand.is_settled()
            || !self.dash_tab_spring.is_settled()
            || !self.settings_tab_spring.is_settled()
            || !self.bar_reveal.is_settled()
        {
            return true;
        }
        self.dock_hover_springs.values().any(|s| !s.is_settled())
    }

    fn step_showcase(&mut self, dt: f32) -> (bool, bool) {
        let prev_t = self.showcase_elapsed;
        let t = (prev_t + dt) % 22.0;
        self.showcase_elapsed = t;

        let mut dirty = true;
        let mut needs_resize = false;

        // Keep telemetry sparkline gently alive without calling OS samplers.
        let prev_sample_slot = (prev_t * 2.0).floor() as i32;
        let curr_sample_slot = (t * 2.0).floor() as i32;
        let cpu = 12.0 + 14.0 * ((t * 0.9).sin() * 0.5 + 0.5);
        self.telemetry.cpu_percent = cpu;
        if curr_sample_slot != prev_sample_slot {
            self.push_cpu_sample(cpu);
        }

        // Keep visualizer running continuously in showcase mode.
        self.visualizer_phase = (self.visualizer_phase + dt * 4.2) % std::f32::consts::TAU;

        // Choreographed overlay transition helper (triggers host resize when opening).
        let target_overlay = if t < 3.5 {
            ActiveOverlay::None
        } else if t < 8.5 {
            ActiveOverlay::QuickSettings
        } else if t < 14.0 {
            ActiveOverlay::Home
        } else if t < 18.5 {
            ActiveOverlay::Start
        } else {
            ActiveOverlay::None
        };
        if self.overlay != target_overlay {
            let prev_rendered = self.rendered_overlay;
            self.set_overlay(target_overlay);
            if target_overlay != ActiveOverlay::None {
                self.rendered_overlay = target_overlay;
            }
            if self.rendered_overlay != prev_rendered {
                needs_resize = true;
            }
            dirty = true;
        }

        // Reset dock hover targets outside the dock sweep window.
        if t < 3.5 {
            let n = self.dock_orb_targets.len();
            if n > 0 {
                let sweep = ((t / 3.5) * (n as f32 + 1.0)).floor() as isize;
                let hovered_idx = if sweep >= 0 && (sweep as usize) < n {
                    Some(sweep as usize)
                } else {
                    None
                };
                self.hovered_dock_index = hovered_idx;
                self.dock_hover_springs
                    .retain(|k, _| self.dock_orb_targets.iter().any(|o| o.key == *k));
                for (i, orb) in self.dock_orb_targets.iter().enumerate() {
                    let target = match hovered_idx {
                        Some(h) if h == i => 1.0,
                        Some(h) if h.abs_diff(i) == 1 => 0.42,
                        Some(h) if h.abs_diff(i) == 2 => 0.14,
                        _ => 0.0,
                    };
                    let spring = self
                        .dock_hover_springs
                        .entry(orb.key)
                        .or_insert_with(|| Spring::new(0.0, SpringConfig::bouncy()));
                    spring.set_target(target);
                }
            }
        } else if self.hovered_dock_index.is_some() {
            self.hovered_dock_index = None;
            for spring in self.dock_hover_springs.values_mut() {
                spring.set_target(0.0);
            }
        }

        // Quick Settings: smoothly animate brightness and volume sliders (in-memory only).
        if (3.5..8.5).contains(&t) {
            let phase = (t - 3.5) / 5.0;
            let bri = 72.0 + 16.5 * (phase * std::f32::consts::TAU).sin();
            let vol = 65.0 + 18.0 * (phase * std::f32::consts::TAU - 0.8).sin();
            self.brightness_percent = Some(bri.clamp(55.0, 88.0).round() as u8);
            self.audio.volume_percent = vol.clamp(42.0, 78.0).round() as u8;
            self.audio.muted = false;
        } else if (8.5..8.7).contains(&t) {
            self.brightness_percent = Some(72);
            self.audio.volume_percent = 65;
        }

        // Home: cycle Dashboard tabs smoothly.
        if (8.5..14.0).contains(&t) {
            let desired_tab = if t < 10.4 {
                DashboardTab::Stash
            } else if t < 12.2 {
                DashboardTab::Todo
            } else {
                DashboardTab::Windows
            };
            if self.dashboard_tab != desired_tab {
                self.dashboard_tab = desired_tab;
                self.dash_tab_spring.set_target(desired_tab.index() as f32);
            }
        }

        // Start: type "24 * 12" character by character from 15.5..18.0s.
        if (14.0..18.5).contains(&t) {
            let demo_query = "24 * 12";
            let chars = if t < 15.5 {
                0
            } else {
                let frac = ((t - 15.5) / 2.2).clamp(0.0, 1.0);
                (frac * demo_query.len() as f32).round() as usize
            };
            let next_q: String = demo_query.chars().take(chars).collect();
            if self.search_query != next_q {
                self.search_query = next_q;
            }
        } else if !self.search_query.is_empty() {
            self.search_query.clear();
        }

        // Theme preview: Light from 18.5..19.7s, then restore saved theme (no disk save).
        let desired_theme = if (18.5..19.7).contains(&t) {
            ThemeMode::Light
        } else {
            self.showcase_saved_theme
        };
        if self.config.theme != desired_theme {
            self.config.theme = desired_theme;
            self.refresh_palette();
            dirty = true;
        }

        // Loop media playback position cleanly.
        if self.media.duration_ms > 0 && self.media_pos_ms >= self.media.duration_ms as f64 {
            self.media_pos_ms = 0.0;
        }

        (dirty, needs_resize)
    }

    /// Step all springs and periodic timers.
    /// Returns `(needs_repaint, needs_host_resize)`.
    pub fn step_animations(&mut self, dt: f32) -> (bool, bool) {
        let (showcase_dirty, showcase_resize) = if self.showcase_mode {
            self.step_showcase(dt)
        } else {
            (false, false)
        };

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

        let mut needs_resize = showcase_resize;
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
        if self.rendered_overlay == ActiveOverlay::Home && self.media.is_playing {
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

        (
            a || b || c || d || e || dock_moving || vis_dirty || timer_dirty || showcase_dirty,
            needs_resize,
        )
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
                self.window_icons.remove(&hwnd);
                self.dock_hover_springs.remove(&(hwnd as u64));
                if self.overlay == ActiveOverlay::DockMenu {
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::LaunchApp(idx) => {
                if let Some(app) = self.apps.get(idx) {
                    hyperui_win32::apps::launch_path(&app.path);
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::LaunchPath(path) => {
                hyperui_win32::apps::launch_path(&path);
                self.set_overlay(ActiveOverlay::None);
            }
            UiAction::LaunchPathArgs { path, args } => {
                hyperui_win32::apps::launch_path_with_args(&path, args);
                self.set_overlay(ActiveOverlay::None);
            }
            UiAction::RevealPath(path) => {
                hyperui_win32::apps::reveal_in_explorer(&path);
                self.set_overlay(ActiveOverlay::None);
            }
            UiAction::TogglePinTaskbar(path) => {
                if self.is_pinned_taskbar(&path) {
                    self.config
                        .pinned_taskbar
                        .retain(|p| !paths_match_app(Path::new(p), &path));
                } else {
                    self.config
                        .pinned_taskbar
                        .push(path.to_string_lossy().to_string());
                }
                self.config.pins_initialized = true;
                self.config.save();
                self.start_context_menu = None;
                if self.overlay == ActiveOverlay::DockMenu {
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::TogglePinStart(path) => {
                if self.is_pinned_start(&path) {
                    self.config
                        .pinned_start
                        .retain(|p| !paths_match_app(Path::new(p), &path));
                } else {
                    self.config
                        .pinned_start
                        .push(path.to_string_lossy().to_string());
                }
                self.config.pins_initialized = true;
                self.config.save();
                self.start_context_menu = None;
                if self.overlay == ActiveOverlay::DockMenu {
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::DismissStartContext => {
                self.start_context_menu = None;
            }
            UiAction::CopyClipboardItem(idx) => {
                if let Some(item) = self.clipboard_history.get(idx).cloned() {
                    hyperui_win32::clipboard::write_clipboard_text(&item);
                    self.set_overlay(ActiveOverlay::None);
                }
            }
            UiAction::Media(cmd) => {
                std::thread::spawn(move || {
                    hyperui_win32::system::init_mta_thread();
                    hyperui_win32::media::send_media_command(cmd);
                });
            }
            UiAction::ToggleFocusTimer => {
                self.focus_alert_until = None;
                if !self.focus_running && self.focus_remaining_secs == 0 {
                    self.focus_remaining_secs = self.config.focus_minutes.max(1) * 60;
                }
                self.focus_running = !self.focus_running;
                self.last_timer_tick = Instant::now();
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
            UiAction::SetFocusMinutes(mins) => {
                let next = mins.clamp(1, 180);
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
                    self.radios.wifi_on = target;
                    hyperui_win32::system::set_wifi_enabled_async(target);
                } else {
                    hyperui_win32::system::open_uri("ms-settings:network-wifi");
                }
            }
            UiAction::ToggleBluetooth => {
                if self.radios.bluetooth_available {
                    let target = !self.radios.bluetooth_on;
                    self.radios.bluetooth_on = target;
                    hyperui_win32::system::set_bluetooth_enabled_async(target);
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
                let next = (self.config.glass_opacity as i16 + delta as i16).clamp(30, 100) as u8;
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
                let pinned_taskbar = self.config.pinned_taskbar.clone();
                let pinned_start = self.config.pinned_start.clone();
                let pins_initialized = self.config.pins_initialized;
                let startup = self.config.launch_on_startup;
                self.config = AppConfig {
                    todos,
                    stash,
                    pinned_taskbar,
                    pinned_start,
                    pins_initialized,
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
    let alpha = (config.glass_opacity.clamp(30, 100) as f32) / 100.0;
    match config.surface {
        SurfaceStyle::Glass => {
            // Translucent frosted glass so the live Windows 11 DWM Acrylic blur shines through cleanly.
            palette.surface_bg = palette
                .surface_bg
                .with_alpha((alpha * 0.56).clamp(0.24, 0.68));
            palette.surface_elevated = palette
                .surface_elevated
                .with_alpha((alpha * 0.72).clamp(0.36, 0.78));
        }
        SurfaceStyle::Tonal => {
            palette.surface_bg = palette
                .surface_bg
                .with_alpha((alpha * 0.78).clamp(0.45, 0.86));
            palette.surface_elevated = palette
                .surface_elevated
                .with_alpha((alpha * 0.90).clamp(0.62, 0.92));
        }
    }
    palette
}

pub fn paths_match_app(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let sa = a
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let sb = b
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if sa.is_empty() || sb.is_empty() {
        return false;
    }
    if sa == sb {
        return true;
    }
    // Common shortcut-to-exe stem aliases (e.g. "Google Chrome.lnk" <-> "chrome.exe", "Microsoft Edge.lnk" <-> "msedge.exe")
    let norm = |s: &str| -> &'static str {
        if s.contains("chrome") {
            "chrome"
        } else if s.contains("msedge") || s == "microsoft edge" {
            "msedge"
        } else if s.contains("brave") {
            "brave"
        } else if s.contains("firefox") {
            "firefox"
        } else if s.contains("explorer") {
            "explorer"
        } else if s.contains("windowsterminal") || s == "terminal" || s == "windows terminal" {
            "wt"
        } else if s.contains("snippingtool") || s.contains("screen sketch") || s.contains("snipping")
        {
            "snipping"
        } else if s == "visual studio code" || s == "code" {
            "code"
        } else {
            ""
        }
    };
    let na = norm(&sa);
    !na.is_empty() && na == norm(&sb)
}

/// Sample the dominant vivid colour from a premultiplied BGRA32 icon bitmap once at load time.
fn sample_icon_tint(bgra: &[u8]) -> Option<Rgba> {
    let pixels = bgra.len() / 4;
    if pixels == 0 {
        return None;
    }
    let stride = (pixels / 64).max(1);
    let (mut sr, mut sg, mut sb, mut weight) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut idx = 0usize;
    while idx < pixels {
        let off = idx * 4;
        let a = bgra[off + 3] as f32;
        if a > 96.0 {
            let inv = 255.0 / a;
            let b = (bgra[off] as f32 * inv).min(255.0);
            let g = (bgra[off + 1] as f32 * inv).min(255.0);
            let r = (bgra[off + 2] as f32 * inv).min(255.0);
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = max_c - min_c;
            if sat > 36.0 && max_c > 60.0 {
                let w = sat / 255.0;
                sr += (r / 255.0) * w;
                sg += (g / 255.0) * w;
                sb += (b / 255.0) * w;
                weight += w;
            }
        }
        idx += stride;
    }
    if weight > 0.25 {
        Some(Rgba::new(sr / weight, sg / weight, sb / weight, 1.0))
    } else {
        None
    }
}
