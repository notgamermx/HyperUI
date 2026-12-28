//! Direct2D/DirectWrite UI views for HyperUI:
//! Floating glass bar, central morphing pill, Home panel, Start/Search,
//! Alt+Tab switcher, Win+V clipboard, Quick Settings, and Settings.

use hyperui_render::{Canvas, FontWeight, TextAlign};
use hyperui_theme::{Point, Rect, Rgba, SurfaceStyle, ThemeMode};
use hyperui_win32::media::MediaCommand;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::calc;
use crate::config::BarEdge;
use crate::search;
use crate::state::{ActiveOverlay, AppState, HitTarget, SettingsTab, UiAction};

pub const BAR_HEIGHT: f32 = 48.0;
pub const BAR_MARGIN: f32 = 10.0;
pub const OVERLAY_GAP: f32 = 10.0;

/// Compute the current overlay panel height (logical px) for host window sizing.
pub fn active_overlay_height(overlay: ActiveOverlay) -> f32 {
    match overlay {
        ActiveOverlay::None => 0.0,
        ActiveOverlay::Home => 310.0,
        ActiveOverlay::Start => 360.0,
        ActiveOverlay::Switcher => 260.0,
        ActiveOverlay::Clipboard => 320.0,
        ActiveOverlay::QuickSettings => 270.0,
        ActiveOverlay::Settings => 404.0,
    }
}

/// Render the entire HyperUI surface (bar + active overlay) and rebuild hit targets.
pub fn render_ui(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, height: f32) {
    state.hit_targets.clear();

    let bar_y = match state.config.bar_edge {
        BarEdge::Bottom => (height - BAR_HEIGHT - BAR_MARGIN).max(0.0),
        BarEdge::Top => BAR_MARGIN,
    };

    render_bar(canvas, state, width, bar_y);

    if state.overlay != ActiveOverlay::None {
        let panel_h = active_overlay_height(state.overlay);
        let panel_y = match state.config.bar_edge {
            BarEdge::Bottom => (bar_y - OVERLAY_GAP - panel_h).max(BAR_MARGIN),
            BarEdge::Top => bar_y + BAR_HEIGHT + OVERLAY_GAP,
        };
        render_overlay(canvas, state, width, panel_y, panel_h);
    }
}

fn push_hit(state: &mut AppState, rect: Rect, action: UiAction) -> bool {
    let hovered = rect.contains(state.cursor);
    state.hit_targets.push(HitTarget { rect, action });
    hovered
}

fn render_bar(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32) {
    let p = state.palette;
    let h = BAR_HEIGHT;
    let radius = 16.0;

    // 1. Left Island: Start + Utility triggers + Running apps
    let left_x = BAR_MARGIN;
    let max_apps = if state.config.show_apps_island {
        state.windows.len().min(5)
    } else {
        0
    };
    let mut base_w = 52.0; // Start button + padding
    if state.config.show_switcher_btn {
        base_w += 42.0;
    }
    if state.config.show_clipboard_btn {
        base_w += 44.0;
    }
    let left_w = (base_w + (max_apps as f32) * 110.0).min(width * 0.38);
    let left_rect = Rect::new(left_x, y, left_w, h);
    canvas.glass_island(
        left_rect,
        radius,
        p.surface_bg,
        p.border,
        p.border_highlight,
    );

    let mut cx = left_x + 8.0;
    let btn_y = y + 8.0;
    let btn_h = h - 16.0;

    // Start button
    let start_rect = Rect::new(cx, btn_y, 36.0, btn_h);
    let start_hov = push_hit(
        state,
        start_rect,
        UiAction::ToggleOverlay(ActiveOverlay::Start),
    );
    let start_bg = if state.overlay == ActiveOverlay::Start {
        p.surface_active
    } else if start_hov {
        p.surface_hover
    } else {
        p.accent_soft
    };
    canvas.fill_rounded_rect(start_rect, 10.0, start_bg);
    canvas.draw_text(
        "H",
        start_rect,
        14.0,
        FontWeight::Bold,
        TextAlign::Center,
        p.accent,
    );
    cx += 42.0;

    // Switcher button
    if state.config.show_switcher_btn {
        let sw_rect = Rect::new(cx, btn_y, 38.0, btn_h);
        let sw_hov = push_hit(
            state,
            sw_rect,
            UiAction::ToggleOverlay(ActiveOverlay::Switcher),
        );
        if state.overlay == ActiveOverlay::Switcher || sw_hov {
            canvas.fill_rounded_rect(
                sw_rect,
                10.0,
                if state.overlay == ActiveOverlay::Switcher {
                    p.surface_active
                } else {
                    p.surface_hover
                },
            );
        }
        canvas.draw_text(
            "Win",
            sw_rect,
            11.5,
            FontWeight::Medium,
            TextAlign::Center,
            p.text_secondary,
        );
        cx += 42.0;
    }

    // Clipboard button
    if state.config.show_clipboard_btn {
        let clip_rect = Rect::new(cx, btn_y, 38.0, btn_h);
        let clip_hov = push_hit(
            state,
            clip_rect,
            UiAction::ToggleOverlay(ActiveOverlay::Clipboard),
        );
        if state.overlay == ActiveOverlay::Clipboard || clip_hov {
            canvas.fill_rounded_rect(
                clip_rect,
                10.0,
                if state.overlay == ActiveOverlay::Clipboard {
                    p.surface_active
                } else {
                    p.surface_hover
                },
            );
        }
        canvas.draw_text(
            "Clip",
            clip_rect,
            11.5,
            FontWeight::Medium,
            TextAlign::Center,
            p.text_secondary,
        );
        cx += 44.0;
    }

    // Running window pills
    let windows_snapshot: Vec<(isize, String, bool)> = state
        .windows
        .iter()
        .take(max_apps)
        .map(|w| (w.hwnd, truncate(&w.title, 13), w.is_active))
        .collect();
    for (hwnd, label, active) in windows_snapshot {
        if cx + 96.0 > left_rect.right() - 6.0 {
            break;
        }
        let item_rect = Rect::new(cx, btn_y, 102.0, btn_h);
        let hov = push_hit(state, item_rect, UiAction::ActivateWindow(hwnd));
        if active {
            canvas.fill_rounded_rect(item_rect, 10.0, p.surface_active);
            // Active indicator dot at bottom
            canvas.fill_circle(
                Point::new(item_rect.center().x, item_rect.bottom() - 2.0),
                2.0,
                p.accent,
            );
        } else if hov {
            canvas.fill_rounded_rect(item_rect, 10.0, p.surface_hover);
        }
        canvas.draw_text(
            &label,
            item_rect.inset(6.0, 0.0),
            12.0,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Regular
            },
            TextAlign::Center,
            if active {
                p.text_primary
            } else {
                p.text_secondary
            },
        );
        cx += 106.0;
    }

    // 2. Center Morphing Pill
    if state.config.show_media_pill {
        let expand_extra = state.pill_expand.value() * 54.0;
        let pill_w = (230.0 + expand_extra).min(width * 0.28);
        let pill_rect = Rect::new((width - pill_w) * 0.5, y, pill_w, h);
        let pill_hov = push_hit(
            state,
            pill_rect,
            UiAction::ToggleOverlay(ActiveOverlay::Home),
        );
        let bg = if state.overlay == ActiveOverlay::Home {
            p.surface_elevated
        } else if pill_hov {
            p.surface_bg.mix(p.accent, 0.14)
        } else {
            p.surface_bg
        };
        canvas.glass_island(pill_rect, h * 0.5, bg, p.border, p.border_highlight);

        let pill_label = if state.focus_running {
            let mins = state.focus_remaining_secs / 60;
            let secs = state.focus_remaining_secs % 60;
            format!("Focus  {:02}:{:02}", mins, secs)
        } else if state.media.has_session && !state.media.title.is_empty() {
            let icon = if state.media.is_playing {
                "▶"
            } else {
                "❚❚"
            };
            format!("{}  {}", icon, truncate(&state.media.title, 22))
        } else if state.trial_mode {
            "HyperUI  •  Trial Mode".to_string()
        } else {
            "HyperUI  •  Home".to_string()
        };

        // Status accent dot
        let dot_color = if state.focus_running {
            p.warning
        } else if state.media.is_playing {
            p.success
        } else {
            p.accent
        };
        canvas.fill_circle(
            Point::new(pill_rect.x + 18.0, pill_rect.center().y),
            4.0,
            dot_color,
        );
        canvas.draw_text(
            &pill_label,
            Rect::new(
                pill_rect.x + 28.0,
                pill_rect.y,
                pill_rect.w - 38.0,
                pill_rect.h,
            ),
            12.5,
            FontWeight::Medium,
            TextAlign::Center,
            p.text_primary,
        );
    }

    // 3. Right Island: Telemetry + Quick Settings + Settings + Clock
    let right_w = if state.config.show_telemetry {
        410.0f32.min(width * 0.36)
    } else {
        220.0
    };
    let right_rect = Rect::new(width - BAR_MARGIN - right_w, y, right_w, h);
    canvas.glass_island(
        right_rect,
        radius,
        p.surface_bg,
        p.border,
        p.border_highlight,
    );

    let mut rx = right_rect.x + 10.0;
    if state.config.show_telemetry {
        let cpu_txt = format!("CPU {:>2.0}%", state.telemetry.cpu_percent);
        let ram_txt = format!("RAM {:>2.0}%", state.telemetry.ram_percent);
        let net_txt = if state.telemetry.net_down_kbps >= 1024.0 {
            format!("↓{:.1}M", state.telemetry.net_down_kbps / 1024.0)
        } else {
            format!("↓{:.0}K", state.telemetry.net_down_kbps)
        };
        let tel_rect = Rect::new(rx, btn_y, 190.0, btn_h);
        canvas.draw_mono_text(
            &format!("{}  {}  {}", cpu_txt, ram_txt, net_txt),
            tel_rect,
            11.0,
            FontWeight::Regular,
            TextAlign::Left,
            p.text_secondary,
        );
        rx += 196.0;
    }

    // Quick Settings (Volume) button
    let qs_rect = Rect::new(rx, btn_y, 64.0, btn_h);
    let qs_hov = push_hit(
        state,
        qs_rect,
        UiAction::ToggleOverlay(ActiveOverlay::QuickSettings),
    );
    if state.overlay == ActiveOverlay::QuickSettings || qs_hov {
        canvas.fill_rounded_rect(
            qs_rect,
            10.0,
            if state.overlay == ActiveOverlay::QuickSettings {
                p.surface_active
            } else {
                p.surface_hover
            },
        );
    }
    let vol_label = if state.audio.muted {
        "Muted".to_string()
    } else {
        format!("Vol {}%", state.audio.volume_percent)
    };
    canvas.draw_text(
        &vol_label,
        qs_rect,
        11.5,
        FontWeight::Medium,
        TextAlign::Center,
        p.text_primary,
    );
    rx += 68.0;

    // Settings button
    let set_rect = Rect::new(rx, btn_y, 32.0, btn_h);
    let set_hov = push_hit(
        state,
        set_rect,
        UiAction::ToggleOverlay(ActiveOverlay::Settings),
    );
    if state.overlay == ActiveOverlay::Settings || set_hov {
        canvas.fill_rounded_rect(
            set_rect,
            10.0,
            if state.overlay == ActiveOverlay::Settings {
                p.surface_active
            } else {
                p.surface_hover
            },
        );
    }
    canvas.draw_text(
        "⚙",
        set_rect,
        13.5,
        FontWeight::Regular,
        TextAlign::Center,
        p.text_secondary,
    );
    rx += 36.0;

    // Clock & Date
    let (time_str, date_str) =
        local_clock_strings(state.config.clock_24h, state.config.show_seconds);
    let clock_w = (right_rect.right() - rx - 8.0).max(74.0);
    if state.config.show_clock_date {
        canvas.draw_text(
            &time_str,
            Rect::new(rx, y + 6.0, clock_w, 18.0),
            13.0,
            FontWeight::SemiBold,
            TextAlign::Right,
            p.text_primary,
        );
        canvas.draw_text(
            &date_str,
            Rect::new(rx, y + 24.0, clock_w, 16.0),
            10.5,
            FontWeight::Regular,
            TextAlign::Right,
            p.text_muted,
        );
    } else {
        canvas.draw_text(
            &time_str,
            Rect::new(rx, y, clock_w, h),
            13.5,
            FontWeight::SemiBold,
            TextAlign::Right,
            p.text_primary,
        );
    }
}

fn render_overlay(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    match state.overlay {
        ActiveOverlay::None => {}
        ActiveOverlay::Home => render_home_panel(canvas, state, width, y, h),
        ActiveOverlay::Start => render_start_panel(canvas, state, width, y, h),
        ActiveOverlay::Switcher => render_switcher_panel(canvas, state, width, y, h),
        ActiveOverlay::Clipboard => render_clipboard_panel(canvas, state, width, y, h),
        ActiveOverlay::QuickSettings => render_quick_settings(canvas, state, width, y, h),
        ActiveOverlay::Settings => render_settings_panel(canvas, state, width, y, h),
    }
}

fn render_home_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 520.0f32.min(width - 24.0);
    let panel = Rect::new((width - w) * 0.5, y, w, h);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    canvas.draw_text(
        "Home",
        Rect::new(panel.x + 18.0, panel.y + 12.0, 200.0, 24.0),
        15.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );

    // Media card (top-left)
    let media_card = Rect::new(panel.x + 16.0, panel.y + 44.0, (w - 44.0) * 0.5, 110.0);
    canvas.fill_rounded_rect(media_card, 14.0, p.surface_bg);
    let track = if state.media.title.is_empty() {
        "No media playing"
    } else {
        &state.media.title
    };
    let artist = if state.media.artist.is_empty() {
        "Windows Media Controls"
    } else {
        &state.media.artist
    };
    canvas.draw_text(
        &truncate(track, 24),
        Rect::new(
            media_card.x + 12.0,
            media_card.y + 12.0,
            media_card.w - 24.0,
            22.0,
        ),
        13.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        &truncate(artist, 28),
        Rect::new(
            media_card.x + 12.0,
            media_card.y + 34.0,
            media_card.w - 24.0,
            18.0,
        ),
        11.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );

    let btn_y = media_card.bottom() - 38.0;
    let bw = (media_card.w - 36.0) / 3.0;
    let prev_r = Rect::new(media_card.x + 10.0, btn_y, bw, 28.0);
    let play_r = Rect::new(prev_r.right() + 8.0, btn_y, bw, 28.0);
    let next_r = Rect::new(play_r.right() + 8.0, btn_y, bw, 28.0);
    draw_button(
        canvas,
        state,
        prev_r,
        "⏮",
        UiAction::Media(MediaCommand::Previous),
        false,
    );
    draw_button(
        canvas,
        state,
        play_r,
        if state.media.is_playing {
            "Pause"
        } else {
            "Play"
        },
        UiAction::Media(MediaCommand::TogglePlayPause),
        true,
    );
    draw_button(
        canvas,
        state,
        next_r,
        "⏭",
        UiAction::Media(MediaCommand::Next),
        false,
    );

    // Focus Timer card (top-right)
    let timer_card = Rect::new(media_card.right() + 12.0, media_card.y, media_card.w, 110.0);
    canvas.fill_rounded_rect(timer_card, 14.0, p.surface_bg);
    canvas.draw_text(
        "Focus Timer",
        Rect::new(
            timer_card.x + 12.0,
            timer_card.y + 10.0,
            timer_card.w - 24.0,
            18.0,
        ),
        11.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_muted,
    );
    let mins = state.focus_remaining_secs / 60;
    let secs = state.focus_remaining_secs % 60;
    canvas.draw_mono_text(
        &format!("{:02}:{:02}", mins, secs),
        Rect::new(
            timer_card.x + 12.0,
            timer_card.y + 30.0,
            timer_card.w - 24.0,
            32.0,
        ),
        22.0,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    let tw = (timer_card.w - 28.0) * 0.5;
    let t_toggle = Rect::new(timer_card.x + 10.0, timer_card.bottom() - 38.0, tw, 28.0);
    let t_reset = Rect::new(t_toggle.right() + 8.0, timer_card.bottom() - 38.0, tw, 28.0);
    draw_button(
        canvas,
        state,
        t_toggle,
        if state.focus_running {
            "Pause"
        } else {
            "Start"
        },
        UiAction::ToggleFocusTimer,
        true,
    );
    draw_button(
        canvas,
        state,
        t_reset,
        "Reset",
        UiAction::ResetFocusTimer,
        false,
    );

    // To-Do list (bottom)
    let todo_card = Rect::new(panel.x + 16.0, media_card.bottom() + 12.0, w - 32.0, 128.0);
    canvas.fill_rounded_rect(todo_card, 14.0, p.surface_bg);
    canvas.draw_text(
        "To-Do & Quick Stash",
        Rect::new(todo_card.x + 12.0, todo_card.y + 10.0, 220.0, 18.0),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_secondary,
    );

    let todos: Vec<(usize, String, bool)> = state
        .config
        .todos
        .iter()
        .enumerate()
        .take(3)
        .map(|(i, t)| (i, t.text.clone(), t.done))
        .collect();
    for (idx, text, done) in todos {
        let row = Rect::new(
            todo_card.x + 10.0,
            todo_card.y + 34.0 + (idx as f32) * 28.0,
            todo_card.w - 20.0,
            24.0,
        );
        let hov = push_hit(state, row, UiAction::ToggleTodo(idx));
        if hov {
            canvas.fill_rounded_rect(row, 8.0, p.surface_hover);
        }
        let mark = if done { "☑" } else { "☐" };
        canvas.draw_text(
            &format!("{}  {}", mark, truncate(&text, 54)),
            row.inset(8.0, 0.0),
            12.0,
            FontWeight::Regular,
            TextAlign::Left,
            if done { p.text_muted } else { p.text_primary },
        );
    }
}

fn render_start_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 480.0f32.min(width - 24.0);
    let panel = Rect::new(BAR_MARGIN, y, w, h);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    // Search box
    let search_box = Rect::new(panel.x + 16.0, panel.y + 16.0, w - 32.0, 38.0);
    canvas.fill_rounded_rect(search_box, 12.0, p.surface_bg);
    canvas.stroke_rounded_rect(search_box, 12.0, 1.0, p.accent.with_alpha(0.55));
    let placeholder = if state.search_query.is_empty() {
        "Type to search apps or calculate (e.g. 24 * 60)..."
    } else {
        &state.search_query
    };
    canvas.draw_text(
        placeholder,
        search_box.inset(12.0, 0.0),
        13.0,
        FontWeight::Regular,
        TextAlign::Left,
        if state.search_query.is_empty() {
            p.text_muted
        } else {
            p.text_primary
        },
    );

    let mut cy = search_box.bottom() + 12.0;

    // Inline calculator banner
    if let Some(val) = calc::evaluate(&state.search_query) {
        let calc_rect = Rect::new(panel.x + 16.0, cy, w - 32.0, 40.0);
        canvas.fill_rounded_rect(calc_rect, 12.0, p.accent_soft);
        canvas.draw_mono_text(
            &format!("= {}", calc::format_number(val)),
            calc_rect.inset(14.0, 0.0),
            15.0,
            FontWeight::Bold,
            TextAlign::Left,
            p.accent,
        );
        cy += 48.0;
    }

    // Ranked apps
    let query = state.search_query.clone();
    let ranked: Vec<(usize, String)> = search::rank_apps(&state.apps, &query, 7)
        .into_iter()
        .filter_map(|entry| {
            state
                .apps
                .iter()
                .position(|a| a.path == entry.path)
                .map(|idx| (idx, entry.name.clone()))
        })
        .collect();

    if ranked.is_empty() {
        canvas.draw_text(
            "No matching applications found",
            Rect::new(panel.x + 20.0, cy + 12.0, w - 40.0, 24.0),
            12.5,
            FontWeight::Regular,
            TextAlign::Left,
            p.text_muted,
        );
    } else {
        for (app_idx, name) in ranked {
            if cy + 34.0 > panel.bottom() - 12.0 {
                break;
            }
            let row = Rect::new(panel.x + 16.0, cy, w - 32.0, 32.0);
            let hov = push_hit(state, row, UiAction::LaunchApp(app_idx));
            if hov {
                canvas.fill_rounded_rect(row, 10.0, p.surface_hover);
            }
            canvas.draw_text(
                &truncate(&name, 46),
                row.inset(12.0, 0.0),
                13.0,
                FontWeight::Medium,
                TextAlign::Left,
                p.text_primary,
            );
            cy += 36.0;
        }
    }
}

fn render_switcher_panel(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    width: f32,
    y: f32,
    h: f32,
) {
    let p = state.palette;
    let w = 680.0f32.min(width - 24.0);
    let panel = Rect::new((width - w) * 0.5, y, w, h);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    canvas.draw_text(
        "Window Switcher",
        Rect::new(panel.x + 18.0, panel.y + 14.0, 240.0, 22.0),
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );

    let items: Vec<(usize, isize, String, bool)> = state
        .windows
        .iter()
        .enumerate()
        .take(6)
        .map(|(i, win)| (i, win.hwnd, truncate(&win.title, 22), win.is_active))
        .collect();

    if items.is_empty() {
        canvas.draw_text(
            "No open application windows",
            panel,
            13.0,
            FontWeight::Regular,
            TextAlign::Center,
            p.text_muted,
        );
        return;
    }

    let cols = 3usize;
    let card_w = (w - 48.0 - 24.0) / (cols as f32);
    let card_h = 88.0;
    for (idx, hwnd, title, active) in items {
        let col = idx % cols;
        let row = idx / cols;
        let rect = Rect::new(
            panel.x + 24.0 + (col as f32) * (card_w + 12.0),
            panel.y + 48.0 + (row as f32) * (card_h + 12.0),
            card_w,
            card_h,
        );
        let hov = push_hit(state, rect, UiAction::ActivateWindow(hwnd));
        let selected = idx == state.switcher_index || hov;
        canvas.fill_rounded_rect(
            rect,
            12.0,
            if selected {
                p.surface_active
            } else {
                p.surface_bg
            },
        );
        if active || selected {
            canvas.stroke_rounded_rect(rect, 12.0, 1.5, p.accent);
        }
        canvas.draw_text(
            &title,
            rect.inset(10.0, 10.0),
            12.5,
            FontWeight::Medium,
            TextAlign::Center,
            p.text_primary,
        );
    }
}

fn render_clipboard_panel(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    width: f32,
    y: f32,
    h: f32,
) {
    let p = state.palette;
    let w = 420.0f32.min(width - 24.0);
    let panel = Rect::new(BAR_MARGIN, y, w, h);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    canvas.draw_text(
        "Clipboard History",
        Rect::new(panel.x + 18.0, panel.y + 14.0, 220.0, 22.0),
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );

    if state.clipboard_history.is_empty() {
        canvas.draw_text(
            "Copy text anywhere to see it here",
            panel,
            12.5,
            FontWeight::Regular,
            TextAlign::Center,
            p.text_muted,
        );
        return;
    }

    let items: Vec<(usize, String)> = state
        .clipboard_history
        .iter()
        .enumerate()
        .take(6)
        .map(|(i, s)| (i, truncate(&s.replace(['\r', '\n'], " "), 46)))
        .collect();
    let mut cy = panel.y + 46.0;
    for (idx, preview) in items {
        let row = Rect::new(panel.x + 16.0, cy, w - 32.0, 38.0);
        let hov = push_hit(state, row, UiAction::CopyClipboardItem(idx));
        canvas.fill_rounded_rect(row, 10.0, if hov { p.surface_hover } else { p.surface_bg });
        canvas.draw_text(
            &preview,
            row.inset(12.0, 0.0),
            12.0,
            FontWeight::Regular,
            TextAlign::Left,
            p.text_primary,
        );
        cy += 44.0;
    }
}

fn render_quick_settings(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    width: f32,
    y: f32,
    h: f32,
) {
    let p = state.palette;
    let w = 340.0f32.min(width - 24.0);
    let panel = Rect::new(width - BAR_MARGIN - w, y, w, h);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    canvas.draw_text(
        "Quick Settings",
        Rect::new(panel.x + 18.0, panel.y + 14.0, 200.0, 22.0),
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );

    // Volume section
    let vol_pct = state.audio.volume_percent;
    canvas.draw_text(
        &format!("Volume  {}%", vol_pct),
        Rect::new(panel.x + 18.0, panel.y + 46.0, 140.0, 18.0),
        12.0,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_secondary,
    );
    canvas.progress_bar(
        Rect::new(panel.x + 18.0, panel.y + 70.0, w - 36.0, 8.0),
        vol_pct as f32 / 100.0,
        p.surface_bg,
        p.accent,
    );

    let bw = (w - 52.0) / 3.0;
    let by = panel.y + 88.0;
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 18.0, by, bw, 30.0),
        "-10%",
        UiAction::SetVolume(vol_pct.saturating_sub(10)),
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 26.0 + bw, by, bw, 30.0),
        if state.audio.muted { "Unmute" } else { "Mute" },
        UiAction::ToggleMute,
        state.audio.muted,
    );
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 34.0 + bw * 2.0, by, bw, 30.0),
        "+10%",
        UiAction::SetVolume((vol_pct + 10).min(100)),
        false,
    );

    // Quick toggles
    let tw = (w - 44.0) * 0.5;
    let ty = by + 44.0;
    let theme_lbl = match state.config.theme {
        ThemeMode::Auto => "Theme: Auto",
        ThemeMode::Dark => "Theme: Dark",
        ThemeMode::Light => "Theme: Light",
    };
    let surf_lbl = match state.config.surface {
        SurfaceStyle::Glass => "Style: Glass",
        SurfaceStyle::Tonal => "Style: Tonal",
    };
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 18.0, ty, tw, 34.0),
        theme_lbl,
        UiAction::CycleTheme,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 26.0 + tw, ty, tw, 34.0),
        surf_lbl,
        UiAction::ToggleSurfaceStyle,
        false,
    );

    // Battery & Power row
    let py = ty + 46.0;
    let power_txt = match state.telemetry.battery_percent {
        Some(pct) if state.telemetry.on_ac_power => format!("Battery {}% (Charging)", pct),
        Some(pct) => format!("Battery {}%", pct),
        None => "AC Power".to_string(),
    };
    canvas.draw_text(
        &power_txt,
        Rect::new(panel.x + 18.0, py, w - 36.0, 20.0),
        11.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );

    let fy = panel.bottom() - 46.0;
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 18.0, fy, tw, 30.0),
        "Lock PC",
        UiAction::LockWorkstation,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(panel.x + 26.0 + tw, fy, tw, 30.0),
        "Quit HyperUI",
        UiAction::QuitApp,
        false,
    );
}

fn render_settings_panel(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    width: f32,
    y: f32,
    h: f32,
) {
    let p = state.palette;
    let w = 480.0f32.min(width - 24.0);
    let panel = Rect::new(width - BAR_MARGIN - w, y, w, h);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    // Header
    canvas.draw_text(
        "HyperUI Settings",
        Rect::new(panel.x + 18.0, panel.y + 12.0, 220.0, 24.0),
        15.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        concat!("v", env!("CARGO_PKG_VERSION")),
        Rect::new(panel.right() - 80.0, panel.y + 14.0, 62.0, 20.0),
        11.0,
        FontWeight::Regular,
        TextAlign::Right,
        p.text_muted,
    );

    // Segmented Tab Bar
    let tab_bar = Rect::new(panel.x + 16.0, panel.y + 42.0, w - 32.0, 32.0);
    canvas.fill_rounded_rect(tab_bar, 10.0, p.surface_bg);
    let tab_w = (tab_bar.w - 8.0) / (SettingsTab::ALL.len() as f32);
    for (idx, tab) in SettingsTab::ALL.iter().copied().enumerate() {
        let tr = Rect::new(
            tab_bar.x + 4.0 + (idx as f32) * tab_w,
            tab_bar.y + 3.0,
            tab_w,
            tab_bar.h - 6.0,
        );
        let active = state.settings_tab == tab;
        let hov = push_hit(state, tr, UiAction::SelectSettingsTab(tab));
        if active {
            canvas.fill_rounded_rect(tr, 8.0, p.surface_active);
            canvas.stroke_rounded_rect(tr, 8.0, 1.0, p.accent.with_alpha(0.6));
        } else if hov {
            canvas.fill_rounded_rect(tr, 8.0, p.surface_hover);
        }
        canvas.draw_text(
            tab.label(),
            tr,
            12.0,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Center,
            if active {
                p.text_primary
            } else {
                p.text_secondary
            },
        );
    }

    // Tab Body
    let content_x = panel.x + 16.0;
    let content_w = w - 32.0;
    let mut cy = tab_bar.bottom() + 12.0;

    match state.settings_tab {
        SettingsTab::General => {
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Bar Position",
                match state.config.bar_edge {
                    BarEdge::Bottom => "Bottom",
                    BarEdge::Top => "Top",
                },
                UiAction::ToggleBarEdge,
            );
            cy += 40.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Auto-hide Bar",
                if state.config.auto_hide { "On" } else { "Off" },
                UiAction::ToggleAutoHide,
            );
            cy += 40.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Clock Format",
                if state.config.clock_24h {
                    "24-Hour"
                } else {
                    "12-Hour"
                },
                UiAction::ToggleClock24h,
            );
            cy += 40.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Show Seconds in Clock",
                if state.config.show_seconds {
                    "On"
                } else {
                    "Off"
                },
                UiAction::ToggleShowSeconds,
            );
            cy += 40.0;
            let focus_val = format!("{} min", state.config.focus_minutes);
            draw_stepper_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Focus Timer Default",
                &focus_val,
                UiAction::AdjustFocusMinutes(-5),
                UiAction::AdjustFocusMinutes(5),
            );
            cy += 40.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Start with Windows",
                if state.config.launch_on_startup {
                    "Enabled"
                } else {
                    "Off"
                },
                UiAction::ToggleLaunchOnStartup,
            );
        }
        SettingsTab::Appearance => {
            let theme_lbl = match state.config.theme {
                ThemeMode::Auto => "Auto (System)",
                ThemeMode::Dark => "Dark",
                ThemeMode::Light => "Light",
            };
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Theme Mode",
                theme_lbl,
                UiAction::CycleTheme,
            );
            cy += 40.0;
            let surf_lbl = match state.config.surface {
                SurfaceStyle::Glass => "Acrylic Glass",
                SurfaceStyle::Tonal => "Mica Tonal",
            };
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Surface Material",
                surf_lbl,
                UiAction::ToggleSurfaceStyle,
            );
            cy += 40.0;
            let acc_row = Rect::new(content_x, cy, content_w, 34.0);
            let acc_hov = push_hit(state, acc_row, UiAction::CycleAccentPreset);
            canvas.fill_rounded_rect(
                acc_row,
                10.0,
                if acc_hov {
                    p.surface_hover
                } else {
                    p.surface_bg
                },
            );
            canvas.draw_text(
                "Accent Color",
                Rect::new(acc_row.x + 12.0, acc_row.y, acc_row.w * 0.55, acc_row.h),
                12.5,
                FontWeight::Medium,
                TextAlign::Left,
                p.text_primary,
            );
            canvas.fill_circle(
                Point::new(acc_row.right() - 104.0, acc_row.center().y),
                6.0,
                state.config.accent_preset.color(),
            );
            canvas.draw_text(
                state.config.accent_preset.label(),
                Rect::new(acc_row.right() - 92.0, acc_row.y, 80.0, acc_row.h),
                12.0,
                FontWeight::SemiBold,
                TextAlign::Right,
                p.accent,
            );
            cy += 40.0;
            let op_val = format!("{}%", state.config.glass_opacity);
            draw_stepper_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Glass Opacity",
                &op_val,
                UiAction::AdjustGlassOpacity(-10),
                UiAction::AdjustGlassOpacity(10),
            );
            cy += 44.0;
            canvas.progress_bar(
                Rect::new(content_x + 4.0, cy, content_w - 8.0, 8.0),
                (state.config.glass_opacity.saturating_sub(50) as f32) / 50.0,
                p.surface_bg,
                p.accent,
            );
        }
        SettingsTab::Islands => {
            let items: [(&str, bool, UiAction); 6] = [
                (
                    "Running Apps Dock",
                    state.config.show_apps_island,
                    UiAction::ToggleAppsIsland,
                ),
                (
                    "Window Switcher Button",
                    state.config.show_switcher_btn,
                    UiAction::ToggleSwitcherBtn,
                ),
                (
                    "Clipboard History Button",
                    state.config.show_clipboard_btn,
                    UiAction::ToggleClipboardBtn,
                ),
                (
                    "Central Morphing Pill",
                    state.config.show_media_pill,
                    UiAction::ToggleMediaPill,
                ),
                (
                    "System Telemetry (CPU/RAM/Net)",
                    state.config.show_telemetry,
                    UiAction::ToggleTelemetry,
                ),
                (
                    "Date Under Clock",
                    state.config.show_clock_date,
                    UiAction::ToggleClockDate,
                ),
            ];
            for (label, enabled, action) in items {
                draw_setting_row(
                    canvas,
                    state,
                    Rect::new(content_x, cy, content_w, 34.0),
                    label,
                    if enabled { "On" } else { "Off" },
                    action,
                );
                cy += 40.0;
            }
        }
        SettingsTab::Shortcuts => {
            let hk_status = if state.trial_mode {
                "Paused (--try)"
            } else if state.config.hotkeys_enabled {
                "Enabled"
            } else {
                "Disabled"
            };
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 34.0),
                "Global Keyboard Shortcuts",
                hk_status,
                UiAction::ToggleHotkeys,
            );
            cy += 44.0;

            let shortcuts = [
                ("Start & Instant Search", "Alt + Space"),
                ("Clipboard History", "Ctrl + Shift + V"),
                ("Live Window Switcher", "Ctrl + Shift + Tab"),
                ("Close Active Overlay", "Esc"),
                ("Cycle Switcher Windows", "Tab / Enter"),
            ];
            for (desc, keys) in shortcuts {
                let row = Rect::new(content_x, cy, content_w, 32.0);
                canvas.fill_rounded_rect(row, 9.0, p.surface_bg);
                canvas.draw_text(
                    desc,
                    Rect::new(row.x + 12.0, row.y, row.w * 0.6, row.h),
                    12.0,
                    FontWeight::Regular,
                    TextAlign::Left,
                    p.text_secondary,
                );
                canvas.draw_mono_text(
                    keys,
                    Rect::new(row.x + row.w * 0.6, row.y, row.w * 0.4 - 12.0, row.h),
                    11.5,
                    FontWeight::SemiBold,
                    TextAlign::Right,
                    p.accent,
                );
                cy += 37.0;
            }
        }
    }

    // Footer buttons
    let bw = (content_w - 16.0) / 3.0;
    let fy = panel.bottom() - 44.0;
    draw_button(
        canvas,
        state,
        Rect::new(content_x, fy, bw, 30.0),
        "Reset Defaults",
        UiAction::ResetDefaults,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(content_x + bw + 8.0, fy, bw, 30.0),
        "Restore Taskbar",
        UiAction::RestoreTaskbar,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(content_x + (bw + 8.0) * 2.0, fy, bw, 30.0),
        "Quit HyperUI",
        UiAction::QuitApp,
        false,
    );
}

fn draw_setting_row(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    row: Rect,
    label: &str,
    value: &str,
    action: UiAction,
) {
    let p = state.palette;
    let hov = push_hit(state, row, action);
    canvas.fill_rounded_rect(row, 10.0, if hov { p.surface_hover } else { p.surface_bg });
    canvas.draw_text(
        label,
        Rect::new(row.x + 12.0, row.y, row.w * 0.64, row.h),
        12.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        value,
        Rect::new(row.x + row.w * 0.64, row.y, row.w * 0.36 - 12.0, row.h),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Right,
        p.accent,
    );
}

fn draw_stepper_row(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    row: Rect,
    label: &str,
    value: &str,
    dec: UiAction,
    inc: UiAction,
) {
    let p = state.palette;
    canvas.fill_rounded_rect(row, 10.0, p.surface_bg);
    canvas.draw_text(
        label,
        Rect::new(row.x + 12.0, row.y, row.w * 0.54, row.h),
        12.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_primary,
    );

    let btn_w = 28.0;
    let btn_h = row.h - 8.0;
    let btn_y = row.y + 4.0;
    let inc_r = Rect::new(row.right() - btn_w - 6.0, btn_y, btn_w, btn_h);
    let val_r = Rect::new(inc_r.x - 62.0, row.y, 58.0, row.h);
    let dec_r = Rect::new(val_r.x - btn_w - 4.0, btn_y, btn_w, btn_h);

    draw_button(canvas, state, dec_r, "-", dec, false);
    canvas.draw_mono_text(
        value,
        val_r,
        12.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        p.accent,
    );
    draw_button(canvas, state, inc_r, "+", inc, false);
}

fn draw_button(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    rect: Rect,
    label: &str,
    action: UiAction,
    accent: bool,
) {
    let p = state.palette;
    let hov = push_hit(state, rect, action);
    let bg = if accent {
        if hov {
            p.accent
        } else {
            p.accent_soft
        }
    } else if hov {
        p.surface_hover
    } else {
        p.surface_bg
    };
    canvas.fill_rounded_rect(rect, 9.0, bg);
    canvas.draw_text(
        label,
        rect,
        12.0,
        FontWeight::Medium,
        TextAlign::Center,
        if accent && hov {
            Rgba::BLACK
        } else {
            p.text_primary
        },
    );
}

fn local_clock_strings(use_24h: bool, show_seconds: bool) -> (String, String) {
    let st = unsafe { GetLocalTime() };
    let time = if use_24h {
        if show_seconds {
            format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
        } else {
            format!("{:02}:{:02}", st.wHour, st.wMinute)
        }
    } else {
        let suffix = if st.wHour >= 12 { "PM" } else { "AM" };
        let hour12 = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        if show_seconds {
            format!("{}:{:02}:{:02} {}", hour12, st.wMinute, st.wSecond, suffix)
        } else {
            format!("{}:{:02} {}", hour12, st.wMinute, suffix)
        }
    };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let m = months
        .get(st.wMonth.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Jan");
    let date = format!("{} {}", m, st.wDay);
    (time, date)
}

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
