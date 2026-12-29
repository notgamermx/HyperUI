//! Direct2D/DirectWrite UI views for HyperUI:
//! Floating glass bar, central morphing pill, Home panel, Start/Search,
//! Alt+Tab switcher, Win+V clipboard, Quick Settings, and Settings.

use hyperui_render::{BarBump, Canvas, FontWeight, TextAlign};
use hyperui_theme::{Point, Rect, Rgba, SurfaceStyle, ThemeMode, ThemePalette};
use hyperui_win32::media::MediaCommand;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};

use crate::calc;
use crate::config::BarEdge;
use crate::search;
use crate::state::{ActiveOverlay, AppState, DashboardTab, HitTarget, SettingsTab, UiAction};

pub const BAR_HEIGHT: f32 = 44.0;
pub const BAR_MARGIN: f32 = 12.0;
pub const OVERLAY_GAP: f32 = 18.0;

/// Compute the current overlay panel height (logical px) for host window sizing.
pub fn active_overlay_height(overlay: ActiveOverlay) -> f32 {
    match overlay {
        ActiveOverlay::None => 0.0,
        ActiveOverlay::Home => 484.0,
        ActiveOverlay::Start => 504.0,
        ActiveOverlay::Switcher => 260.0,
        ActiveOverlay::Clipboard => 320.0,
        ActiveOverlay::QuickSettings => 456.0,
        ActiveOverlay::Settings => 468.0,
    }
}

/// Render the entire HyperUI surface (bar + active overlay) and rebuild hit targets.
pub fn render_ui(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, height: f32) {
    state.hit_targets.clear();
    state.interactive_regions.clear();
    state.switcher_thumb_slots.clear();
    state.volume_slider_rects.clear();
    state.volume_scroll_rects.clear();
    state.dock_window_rects.clear();
    state.brightness_slider_rect = None;
    state.media_seek_rect = None;
    state.active_overlay_rect = None;

    let reveal = if state.config.auto_hide {
        state.bar_reveal.value().clamp(0.0, 1.0)
    } else {
        1.0
    };
    let slide_px = (1.0 - reveal) * (BAR_HEIGHT + BAR_MARGIN + 8.0);
    let base_bar_y = match state.config.bar_edge {
        BarEdge::Bottom => (height - BAR_HEIGHT - BAR_MARGIN).max(0.0),
        BarEdge::Top => BAR_MARGIN,
    };
    let bar_y = match state.config.bar_edge {
        BarEdge::Bottom => base_bar_y + slide_px,
        BarEdge::Top => base_bar_y - slide_px,
    };

    if reveal > 0.02 || state.rendered_overlay != ActiveOverlay::None {
        render_bar(canvas, state, width, bar_y);
    }

    let active_ov = state.rendered_overlay;
    let anim_t = if state.config.overlay_animations {
        state.overlay_anim.value()
    } else if active_ov != ActiveOverlay::None {
        1.0
    } else {
        0.0
    };

    if active_ov != ActiveOverlay::None && anim_t > 0.01 {
        let panel_h = active_overlay_height(active_ov);
        let panel_y = match state.config.bar_edge {
            BarEdge::Bottom => (base_bar_y - OVERLAY_GAP - panel_h).max(BAR_MARGIN),
            BarEdge::Top => base_bar_y + BAR_HEIGHT + OVERLAY_GAP,
        };
        let bar = bar_rect(width, base_bar_y);
        let origin_x = match active_ov {
            ActiveOverlay::QuickSettings => bar.x + 172.0,
            ActiveOverlay::Home => bar.right() - 172.0,
            ActiveOverlay::Settings => bar.right() - 240.0,
            _ => width * 0.5,
        };
        let origin_y = match state.config.bar_edge {
            BarEdge::Bottom => panel_y + panel_h,
            BarEdge::Top => panel_y,
        };
        let slide_dir = match state.config.bar_edge {
            BarEdge::Bottom => 1.0,
            BarEdge::Top => -1.0,
        };
        let translate_y = (1.0 - anim_t) * 26.0 * slide_dir;
        let scale = 0.92 + 0.08 * anim_t;
        let opacity = anim_t.clamp(0.0, 1.0);

        canvas.with_layer_transform(
            Point::new(origin_x, origin_y),
            translate_y,
            scale,
            opacity,
            |canvas| {
                render_overlay(canvas, state, active_ov, width, panel_y, panel_h);
            },
        );
    }
}

fn push_hit(state: &mut AppState, rect: Rect, action: UiAction) -> bool {
    let hovered = rect.contains(state.cursor);
    state.hit_targets.push(HitTarget { rect, action });
    hovered
}

// ============================================================================
// Floating bar: one liquid-glass capsule with a raised centre dock
//   [ CPU well | Wi-Fi  Vol  Battery ]  ( Start  apps…  Clip  Gear  Ring )  [ Media well | Date • Time ]
// ============================================================================

const DOCK_BTN: f32 = 36.0;
const DOCK_GAP: f32 = 8.0;
const BUMP_H: f32 = 9.0;
const GOLD: u32 = 0xF6C453;
const GOLD_DEEP: u32 = 0xE89B2C;

/// Logical rect of the floating bar body (the raised centre bump extends beyond it).
fn bar_rect(width: f32, y: f32) -> Rect {
    let w = (width - BAR_MARGIN * 4.0).clamp(320.0f32.min(width), 1480.0);
    Rect::new((width - w) * 0.5, y, w, BAR_HEIGHT)
}

fn bar_glass_bg(p: &ThemePalette) -> Rgba {
    if p.is_dark {
        Rgba::from_hex(0x0B1014)
            .mix(p.accent, 0.12)
            .with_alpha((p.surface_elevated.a * 0.86).clamp(0.40, 0.74))
    } else {
        p.surface_elevated
            .with_alpha((p.surface_elevated.a * 0.90).clamp(0.50, 0.82))
    }
}

/// Recessed glass "well" used for the CPU and media capsules inside the bar.
fn draw_well(canvas: &Canvas<'_>, p: &ThemePalette, rect: Rect, hovered: bool) {
    let r = rect.h * 0.5;
    let (top, bot) = if p.is_dark {
        (Rgba::BLACK.with_alpha(0.30), Rgba::BLACK.with_alpha(0.14))
    } else {
        (Rgba::BLACK.with_alpha(0.08), Rgba::BLACK.with_alpha(0.03))
    };
    canvas.fill_rounded_vgradient(rect, r, top, bot);
    if hovered {
        canvas.fill_rounded_rect(rect, r, p.surface_hover);
    }
    canvas.stroke_rounded_rect(
        rect.inset(0.5, 0.5),
        r,
        1.0,
        Rgba::WHITE.with_alpha(if p.is_dark { 0.10 } else { 0.55 }),
    );
}

fn draw_bar_divider(canvas: &Canvas<'_>, p: &ThemePalette, x: f32, cy: f32) {
    canvas.draw_line(
        Point::new(x, cy - 11.0),
        Point::new(x, cy + 11.0),
        1.0,
        if p.is_dark {
            Rgba::WHITE.with_alpha(0.16)
        } else {
            Rgba::BLACK.with_alpha(0.12)
        },
    );
}

/// Glossy circular glass button used by the centre dock.
fn draw_dock_orb(
    canvas: &Canvas<'_>,
    p: &ThemePalette,
    c: Point,
    r: f32,
    hovered: bool,
    active: bool,
) {
    let base = bar_glass_bg(p);
    let bg = if active {
        base.mix(p.accent, 0.32)
    } else if hovered {
        base.mix(p.accent, 0.18)
    } else {
        base.mix(Rgba::WHITE, 0.05)
    };
    let rect = Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0);
    canvas.liquid_pill(rect, r, bg, p.accent, p.is_dark);
    // Soft specular cap on the upper half of the orb
    canvas.fill_rounded_vgradient(
        Rect::new(c.x - r * 0.62, c.y - r + 2.0, r * 1.24, r * 0.8),
        r * 0.4,
        Rgba::WHITE.with_alpha(if p.is_dark { 0.20 } else { 0.45 }),
        Rgba::WHITE.with_alpha(0.0),
    );
}

/// Golden 2×2 rounded-square start glyph.
fn draw_start_glyph(canvas: &Canvas<'_>, c: Point, size: f32) {
    let cell = (size - 2.5) * 0.5;
    for i in 0..4 {
        let cx = c.x - size * 0.5 + (i % 2) as f32 * (cell + 2.5);
        let cy = c.y - size * 0.5 + (i / 2) as f32 * (cell + 2.5);
        canvas.fill_rounded_vgradient(
            Rect::new(cx, cy, cell, cell),
            2.2,
            Rgba::from_hex(GOLD).mix(Rgba::WHITE, 0.25),
            Rgba::from_hex(GOLD_DEEP),
        );
    }
}

fn render_bar(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32) {
    let p = state.palette;
    let h = BAR_HEIGHT;
    let bar = bar_rect(width, y);
    let cy = bar.center().y;
    let upward = state.config.bar_edge == BarEdge::Bottom;

    let show_cpu = state.config.show_telemetry;
    let show_center = state.config.show_media_pill;
    let show_clip = state.config.show_clipboard_btn;
    let show_orb = state.config.show_switcher_btn;
    let max_dock_apps = if state.config.show_apps_island {
        let cap = if width < 1050.0 {
            3
        } else if width < 1280.0 {
            5
        } else {
            7
        };
        state.windows.len().min(cap)
    } else {
        0
    };

    // Centre dock geometry → raised bump
    let n_btns = 2 + max_dock_apps + show_clip as usize + show_orb as usize;
    let group_w = n_btns as f32 * DOCK_BTN + (n_btns.saturating_sub(1)) as f32 * DOCK_GAP;
    let bump = BarBump {
        center_x: bar.center().x,
        half_width: group_w * 0.5 + 8.0,
        shoulder: 30.0,
        height: BUMP_H,
        upward,
    };
    canvas.liquid_bar(bar, Some(bump), bar_glass_bg(&p), p.accent, p.is_dark);
    let full = if upward {
        Rect::new(bar.x, bar.y - BUMP_H, bar.w, h + BUMP_H)
    } else {
        Rect::new(bar.x, bar.y, bar.w, h + BUMP_H)
    };
    state.interactive_regions.push(full);
    let dock_cy = if upward {
        bar.y + (h - BUMP_H) * 0.5
    } else {
        bar.y + (h + BUMP_H) * 0.5
    };

    // -------------------------------------------------------------------------
    // LEFT: CPU well  |  Wi-Fi · Volume · Battery (opens Quick Settings)
    // -------------------------------------------------------------------------
    let mut x = bar.x + 6.0;
    if show_cpu {
        let cpu_r = Rect::new(x, bar.y + 6.0, 128.0, h - 12.0);
        let hov = push_hit(state, cpu_r, UiAction::ToggleOverlay(ActiveOverlay::Home));
        draw_well(canvas, &p, cpu_r, hov);
        canvas.draw_cpu_icon(
            Rect::new(cpu_r.x + 12.0, cy - 8.0, 16.0, 16.0),
            p.text_secondary,
        );
        canvas.draw_text(
            &format!("{:.0}%", state.telemetry.cpu_percent),
            Rect::new(cpu_r.x + 33.0, cpu_r.y, 34.0, cpu_r.h),
            12.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            p.text_primary,
        );
        canvas.draw_sparkline(
            Rect::new(
                cpu_r.x + 68.0,
                cpu_r.y + 8.0,
                cpu_r.w - 80.0,
                cpu_r.h - 16.0,
            ),
            &state.cpu_history,
            Rgba::from_hex(GOLD),
        );
        x = cpu_r.right() + 12.0;
        draw_bar_divider(canvas, &p, x, cy);
        x += 10.0;
    }

    {
        let has_bat = state.telemetry.battery_percent.is_some();
        let status_w = if has_bat { 118.0 } else { 116.0 };
        let status_r = Rect::new(x, bar.y + 6.0, status_w + 16.0, h - 12.0);
        state.volume_scroll_rects.push(status_r);
        let hov = push_hit(
            state,
            status_r,
            UiAction::ToggleOverlay(ActiveOverlay::QuickSettings),
        );
        if state.overlay == ActiveOverlay::QuickSettings {
            canvas.fill_rounded_rect(status_r, status_r.h * 0.5, p.accent.with_alpha(0.16));
        } else if hov {
            canvas.fill_rounded_rect(status_r, status_r.h * 0.5, p.surface_hover);
        }

        let mut sx = status_r.x + 10.0;
        let wifi_r = Rect::new(sx, cy - 7.5, 16.0, 15.0);
        let wifi_off = state.radios.wifi_available && !state.radios.wifi_on;
        canvas.draw_wifi_icon(
            wifi_r,
            if wifi_off {
                p.text_muted
            } else {
                p.text_primary
            },
        );
        if wifi_off {
            canvas.draw_line(
                Point::new(wifi_r.x + 2.0, wifi_r.bottom() - 2.0),
                Point::new(wifi_r.right() - 2.0, wifi_r.y + 2.0),
                1.4,
                p.danger,
            );
        }
        sx += 30.0;
        canvas.draw_speaker_icon(
            Rect::new(sx, cy - 7.5, 16.0, 15.0),
            state.audio.muted,
            if state.audio.muted {
                p.text_muted
            } else {
                p.text_primary
            },
        );
        sx += 30.0;
        if let Some(bat) = state.telemetry.battery_percent {
            let fill = if state.telemetry.on_ac_power {
                p.success
            } else if bat <= 20 {
                p.danger
            } else {
                p.text_primary
            };
            canvas.draw_battery_icon(
                Rect::new(sx, cy - 6.0, 20.0, 12.0),
                bat,
                p.text_secondary,
                fill,
            );
            canvas.draw_text(
                &format!("{}%", bat),
                Rect::new(sx + 25.0, bar.y, 36.0, h),
                12.5,
                FontWeight::Medium,
                TextAlign::Left,
                p.text_primary,
            );
        } else {
            canvas.draw_text(
                &format!("RAM {:.0}%", state.telemetry.ram_percent),
                Rect::new(sx, bar.y, 62.0, h),
                12.0,
                FontWeight::Medium,
                TextAlign::Left,
                p.text_primary,
            );
        }
    }

    // -------------------------------------------------------------------------
    // RIGHT: Date • Time (opens Home)
    // -------------------------------------------------------------------------
    let (time_str, date_str) =
        local_clock_strings(state.config.clock_24h, state.config.show_seconds);
    let time_w = match (state.config.clock_24h, state.config.show_seconds) {
        (true, false) => 42.0,
        (true, true) => 62.0,
        (false, false) => 64.0,
        (false, true) => 84.0,
    };
    let (date_w, dot_w) = if state.config.show_clock_date {
        (56.0, 14.0)
    } else {
        (0.0, 0.0)
    };
    let clock_inner = date_w + dot_w + time_w;
    let clock_r = Rect::new(
        bar.right() - 18.0 - clock_inner - 12.0,
        bar.y + 6.0,
        clock_inner + 24.0,
        h - 12.0,
    );
    let clock_hov = push_hit(state, clock_r, UiAction::ToggleOverlay(ActiveOverlay::Home));
    if state.overlay == ActiveOverlay::Home {
        canvas.fill_rounded_rect(clock_r, clock_r.h * 0.5, p.accent.with_alpha(0.16));
    } else if clock_hov {
        canvas.fill_rounded_rect(clock_r, clock_r.h * 0.5, p.surface_hover);
    }
    let mut tx = clock_r.x + 12.0;
    if state.config.show_clock_date {
        canvas.draw_text(
            &date_str,
            Rect::new(tx, bar.y, date_w, h),
            12.5,
            FontWeight::Medium,
            TextAlign::Right,
            p.text_secondary,
        );
        tx += date_w;
        canvas.fill_circle(Point::new(tx + dot_w * 0.5, cy), 1.6, p.text_muted);
        tx += dot_w;
    }
    canvas.draw_text(
        &time_str,
        Rect::new(tx, bar.y, time_w, h),
        13.0,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    let right_divider_x = clock_r.x - 8.0;
    draw_bar_divider(canvas, &p, right_divider_x, cy);

    // -------------------------------------------------------------------------
    // RIGHT OF DOCK: Media well (Now Playing / Focus) or inline volume slider
    // -------------------------------------------------------------------------
    let bump_right = bump.center_x + bump.half_width + bump.shoulder;
    let media_x = bump_right + 2.0;
    let media_max = right_divider_x - 10.0 - media_x;
    if show_center && media_max > 120.0 {
        let extra = state.pill_expand.value() * 20.0;
        let mw = (232.0 + extra).min(media_max);
        let media_r = Rect::new(media_x, bar.y + 5.0, mw, h - 10.0);
        state.volume_scroll_rects.push(media_r);

        let focus_alert = state.is_focus_alert_active();
        let show_media_card = focus_alert
            || state.focus_running
            || (state.media.has_session && state.media.is_playing && !state.media.title.is_empty());

        if show_media_card {
            let card_action = if focus_alert {
                UiAction::DismissFocusAlert
            } else {
                UiAction::ToggleOverlay(ActiveOverlay::Home)
            };
            let hov = push_hit(state, media_r, card_action);
            draw_well(canvas, &p, media_r, hov);
            if focus_alert {
                canvas.fill_rounded_rect(media_r, media_r.h * 0.5, p.success.with_alpha(0.22));
            }

            let badge_c = Point::new(media_r.x + 19.0, media_r.center().y);
            let br = 13.5;
            if focus_alert {
                canvas.fill_circle(badge_c, br, p.success);
                draw_glyph(
                    canvas,
                    Glyph::Check,
                    Rect::new(badge_c.x - 7.0, badge_c.y - 7.0, 14.0, 14.0),
                    Rgba::from_hex(0x0B1014),
                    p.success,
                );
            } else if state.focus_running {
                canvas.fill_circle(badge_c, br, p.accent);
                let total = (state.config.focus_minutes.max(1) * 60) as f32;
                let frac = (state.focus_remaining_secs as f32 / total).clamp(0.05, 1.0);
                canvas.draw_ring_gauge(
                    badge_c,
                    6.5,
                    frac,
                    Rgba::from_hex(0x0B1014).with_alpha(0.30),
                    Rgba::from_hex(0x0B1014),
                );
            } else if let Some((art_key, bmp)) = state.media_art.as_ref() {
                let art_r = Rect::new(badge_c.x - br, badge_c.y - br, br * 2.0, br * 2.0);
                canvas.draw_bgra_rounded(*art_key, art_r, br, bmp.size, &bmp.bgra);
                canvas.stroke_circle(badge_c, br, 1.0, Rgba::WHITE.with_alpha(0.35));
            } else {
                canvas.fill_circle(badge_c, br, p.accent);
                canvas.draw_music_icon(
                    Rect::new(badge_c.x - 8.0, badge_c.y - 8.0, 16.0, 16.0),
                    Rgba::from_hex(0x0B1014),
                );
            }

            let (title, subtitle) = if focus_alert {
                (
                    "Focus complete!".to_string(),
                    "Click to dismiss".to_string(),
                )
            } else if state.focus_running {
                let mins = state.focus_remaining_secs / 60;
                let secs = state.focus_remaining_secs % 60;
                (
                    format!("Focus  {:02}:{:02}", mins, secs),
                    "Deep work session".to_string(),
                )
            } else {
                let sub = if state.media.artist.is_empty() {
                    "Now Playing".to_string()
                } else {
                    truncate(&state.media.artist, 26)
                };
                (truncate(&state.media.title, 26), sub)
            };
            let text_x = media_r.x + 40.0;
            let text_w = (media_r.w - if focus_alert { 50.0 } else { 74.0 }).max(30.0);
            canvas.draw_text(
                &title,
                Rect::new(text_x, media_r.y + 2.0, text_w, 17.0),
                12.0,
                FontWeight::SemiBold,
                TextAlign::Left,
                p.text_primary,
            );
            canvas.draw_text(
                &subtitle,
                Rect::new(text_x, media_r.y + 17.0, text_w, 15.0),
                10.5,
                FontWeight::Regular,
                TextAlign::Left,
                p.text_secondary,
            );
            if !focus_alert {
                let ctrl_rect = Rect::new(
                    media_r.right() - 32.0,
                    media_r.y + 5.0,
                    24.0,
                    media_r.h - 10.0,
                );
                let ctrl_hov = push_hit(
                    state,
                    ctrl_rect,
                    if state.focus_running {
                        UiAction::ToggleFocusTimer
                    } else {
                        UiAction::Media(MediaCommand::TogglePlayPause)
                    },
                );
                if ctrl_hov {
                    canvas.fill_circle(ctrl_rect.center(), 12.0, p.surface_hover);
                }
                canvas.draw_pause_icon(ctrl_rect.inset(6.0, 6.0), p.text_primary);
            }
        } else {
            // Inline volume slider well
            draw_well(canvas, &p, media_r, false);
            let mute_rect = Rect::new(media_r.x + 5.0, media_r.y + 3.0, 28.0, media_r.h - 6.0);
            if push_hit(state, mute_rect, UiAction::ToggleMute) {
                canvas.fill_circle(mute_rect.center(), 13.0, p.surface_hover);
            }
            canvas.draw_speaker_icon(
                Rect::new(mute_rect.x + 6.0, cy - 7.5, 16.0, 15.0),
                state.audio.muted,
                if state.audio.muted {
                    p.text_muted
                } else {
                    p.text_primary
                },
            );
            let track_x = media_r.x + 40.0;
            let track_w = (media_r.w - 90.0).max(40.0);
            let track_rect = Rect::new(track_x, cy - 3.0, track_w, 6.0);
            let slider_hit = Rect::new(track_x, media_r.y, track_w, media_r.h);
            state.volume_slider_rects.push(slider_hit);
            let active = state.dragging_volume_rect.is_some() || slider_hit.contains(state.cursor);
            let frac = if state.audio.muted {
                0.0
            } else {
                state.audio.volume_percent as f32 / 100.0
            };
            canvas.progress_bar(track_rect, frac, Rgba::WHITE.with_alpha(0.14), p.accent);
            let thumb_c = Point::new(track_rect.x + track_rect.w * frac.clamp(0.0, 1.0), cy);
            let tr = if active { 6.5 } else { 5.0 };
            canvas.fill_circle(thumb_c, tr + 1.5, p.accent.with_alpha(0.32));
            canvas.fill_circle(thumb_c, tr, p.text_primary);
            let vol_txt = if state.audio.muted {
                "Mute".to_string()
            } else {
                format!("{}%", state.audio.volume_percent)
            };
            canvas.draw_text(
                &vol_txt,
                Rect::new(media_r.right() - 46.0, media_r.y, 36.0, media_r.h),
                12.0,
                FontWeight::SemiBold,
                TextAlign::Right,
                p.text_primary,
            );
        }
    }

    // -------------------------------------------------------------------------
    // CENTRE DOCK: Start · running apps · Clipboard · Settings · Switcher ring
    // -------------------------------------------------------------------------
    let r = DOCK_BTN * 0.5;
    let mut bx = bump.center_x - group_w * 0.5 + r;

    // Start
    {
        let c = Point::new(bx, dock_cy);
        let hit = Rect::new(c.x - r, c.y - r, DOCK_BTN, DOCK_BTN);
        let hov = push_hit(state, hit, UiAction::ToggleOverlay(ActiveOverlay::Start));
        draw_dock_orb(canvas, &p, c, r, hov, state.overlay == ActiveOverlay::Start);
        draw_start_glyph(canvas, c, 15.0);
        bx += DOCK_BTN + DOCK_GAP;
    }

    // Running apps
    let windows_snapshot: Vec<(isize, String, bool)> = state
        .windows
        .iter()
        .take(max_dock_apps)
        .map(|w| (w.hwnd, w.title.clone(), w.is_active))
        .collect();
    for (hwnd, title, active) in windows_snapshot {
        let lift = state.dock_hover_level(hwnd);
        let c = Point::new(bx, dock_cy - 2.0 * lift);
        let rr = r + 1.5 * lift;
        let hit = Rect::new(bx - r, dock_cy - r, DOCK_BTN, DOCK_BTN);
        state.dock_window_rects.push((hit, hwnd));
        let hov = push_hit(state, hit, UiAction::ActivateWindow(hwnd));
        draw_dock_orb(canvas, &p, c, rr, hov, false);
        if active {
            canvas.stroke_circle(c, rr + 1.0, 1.4, p.accent.with_alpha(0.65));
        }
        let icon_sz = 20.0 + 3.0 * lift;
        let icon_r = Rect::new(c.x - icon_sz * 0.5, c.y - icon_sz * 0.5, icon_sz, icon_sz);
        if let Some(icon) = state.ensure_window_icon(hwnd) {
            canvas.draw_bgra_icon((hwnd as u64) ^ 0x1000_0000, icon_r, icon.size, &icon.bgra);
        } else {
            canvas.fill_rounded_rect(icon_r, 6.0, p.accent_soft);
            let initial = title
                .chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('A')
                .to_ascii_uppercase()
                .to_string();
            canvas.draw_text(
                &initial,
                icon_r,
                11.5,
                FontWeight::Bold,
                TextAlign::Center,
                p.accent,
            );
        }
        // Running / focused indicator dot under the orb
        let dot_y = if upward {
            dock_cy + r + 4.0
        } else {
            dock_cy - r - 4.0
        };
        if active {
            canvas.fill_rounded_rect(Rect::new(bx - 5.0, dot_y - 1.1, 10.0, 2.2), 1.1, p.accent);
        } else {
            canvas.fill_circle(Point::new(bx, dot_y), 1.3, p.text_muted);
        }
        bx += DOCK_BTN + DOCK_GAP;
    }

    // Clipboard
    if show_clip {
        let c = Point::new(bx, dock_cy);
        let hit = Rect::new(c.x - r, c.y - r, DOCK_BTN, DOCK_BTN);
        let on = state.overlay == ActiveOverlay::Clipboard;
        let hov = push_hit(
            state,
            hit,
            UiAction::ToggleOverlay(ActiveOverlay::Clipboard),
        );
        draw_dock_orb(canvas, &p, c, r, hov, on);
        canvas.draw_clipboard_icon(
            Rect::new(c.x - 8.5, c.y - 8.5, 17.0, 17.0),
            if on { p.accent } else { p.text_primary },
        );
        bx += DOCK_BTN + DOCK_GAP;
    }

    // Settings
    {
        let c = Point::new(bx, dock_cy);
        let hit = Rect::new(c.x - r, c.y - r, DOCK_BTN, DOCK_BTN);
        let on = state.overlay == ActiveOverlay::Settings;
        let hov = push_hit(state, hit, UiAction::ToggleOverlay(ActiveOverlay::Settings));
        draw_dock_orb(canvas, &p, c, r, hov, on);
        canvas.draw_gear_icon(
            Rect::new(c.x - 9.0, c.y - 9.0, 18.0, 18.0),
            if on { p.accent } else { p.text_primary },
        );
        bx += DOCK_BTN + DOCK_GAP;
    }

    // Switcher ring (RAM usage / focus progress)
    if show_orb {
        let c = Point::new(bx, dock_cy);
        let hit = Rect::new(c.x - r, c.y - r, DOCK_BTN, DOCK_BTN);
        let on = state.overlay == ActiveOverlay::Switcher;
        let hov = push_hit(state, hit, UiAction::ToggleOverlay(ActiveOverlay::Switcher));
        draw_dock_orb(canvas, &p, c, r, hov, on);
        let ring_frac = if state.focus_running {
            let total = (state.config.focus_minutes.max(1) * 60) as f32;
            (state.focus_remaining_secs as f32 / total).clamp(0.05, 1.0)
        } else {
            (state.telemetry.ram_percent / 100.0).clamp(0.08, 1.0)
        };
        canvas.draw_ring_gauge(
            c,
            9.5,
            ring_frac,
            Rgba::WHITE.with_alpha(0.16),
            Rgba::from_hex(GOLD),
        );
    }
}

fn render_overlay(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    overlay: ActiveOverlay,
    width: f32,
    y: f32,
    h: f32,
) {
    match overlay {
        ActiveOverlay::None => {}
        ActiveOverlay::Home => render_home_panel(canvas, state, width, y, h),
        ActiveOverlay::Start => render_start_panel(canvas, state, width, y, h),
        ActiveOverlay::Switcher => render_switcher_panel(canvas, state, width, y, h),
        ActiveOverlay::Clipboard => render_clipboard_panel(canvas, state, width, y, h),
        ActiveOverlay::QuickSettings => render_quick_settings(canvas, state, width, y, h),
        ActiveOverlay::Settings => render_settings_panel(canvas, state, width, y, h),
    }
}

// ============================================================================
// Shared panel helpers
// ============================================================================

#[derive(Clone, Copy)]
enum Glyph {
    Bell,
    Target,
    Moon,
    Screenshot,
    Dropper,
    Cast,
    Accessibility,
    Lock,
    Power,
    Search,
    Plus,
    Close,
    Check,
    Sun,
    Gear,
}

/// Draw a small line-art glyph inside `r`. `bg` is the colour behind the glyph (used for cut-outs).
fn draw_glyph(canvas: &Canvas<'_>, g: Glyph, r: Rect, c: Rgba, bg: Rgba) {
    let s = r.w.min(r.h);
    let u = s / 16.0;
    let ox = r.center().x - 8.0 * u;
    let oy = r.center().y - 8.0 * u;
    let pt = |x: f32, y: f32| Point::new(ox + x * u, oy + y * u);
    let rc = |x: f32, y: f32, w: f32, h: f32| Rect::new(ox + x * u, oy + y * u, w * u, h * u);
    let lw = (1.5 * u).max(1.1);
    match g {
        Glyph::Bell => {
            canvas.stroke_rounded_rect(rc(4.0, 2.8, 8.0, 9.6), 3.8 * u, lw, c);
            canvas.draw_line(pt(2.5, 12.2), pt(13.5, 12.2), lw, c);
            canvas.fill_circle(pt(8.0, 14.2), 1.4 * u, c);
            canvas.draw_line(pt(8.0, 1.4), pt(8.0, 2.8), lw, c);
        }
        Glyph::Target => {
            canvas.stroke_circle(pt(8.0, 8.0), 6.2 * u, lw, c);
            canvas.stroke_circle(pt(8.0, 8.0), 3.2 * u, lw, c);
            canvas.fill_circle(pt(8.0, 8.0), 1.2 * u, c);
        }
        Glyph::Moon => {
            canvas.fill_circle(pt(7.5, 8.5), 6.0 * u, c);
            canvas.fill_circle(pt(10.6, 5.6), 5.0 * u, bg);
        }
        Glyph::Screenshot => {
            let (x0, y0, x1, y1, k) = (2.0, 3.0, 14.0, 13.0, 3.2);
            for (cx, cy, dx, dy) in [
                (x0, y0, 1.0, 1.0),
                (x1, y0, -1.0, 1.0),
                (x0, y1, 1.0, -1.0),
                (x1, y1, -1.0, -1.0),
            ] {
                canvas.draw_line(pt(cx, cy), pt(cx + k * dx, cy), lw, c);
                canvas.draw_line(pt(cx, cy), pt(cx, cy + k * dy), lw, c);
            }
            canvas.stroke_circle(pt(8.0, 8.0), 2.2 * u, lw, c);
        }
        Glyph::Dropper => {
            canvas.draw_line(pt(4.0, 12.0), pt(10.0, 6.0), lw * 1.2, c);
            canvas.draw_line(pt(10.5, 5.5), pt(12.8, 3.2), lw * 2.6, c);
            canvas.draw_line(pt(8.5, 4.0), pt(12.0, 7.5), lw, c);
            canvas.draw_line(pt(2.6, 13.4), pt(4.0, 12.0), lw, c);
        }
        Glyph::Cast => {
            canvas.draw_line(pt(1.8, 6.0), pt(1.8, 3.4), lw, c);
            canvas.draw_line(pt(1.8, 3.4), pt(14.2, 3.4), lw, c);
            canvas.draw_line(pt(14.2, 3.4), pt(14.2, 12.6), lw, c);
            canvas.draw_line(pt(14.2, 12.6), pt(9.0, 12.6), lw, c);
            canvas.fill_circle(pt(2.6, 12.4), 1.3 * u, c);
            canvas.draw_line(pt(1.8, 9.0), pt(5.0, 12.4), lw, c);
            canvas.draw_line(pt(1.8, 6.4), pt(7.4, 12.4), lw, c);
        }
        Glyph::Accessibility => {
            canvas.fill_circle(pt(8.0, 2.8), 1.7 * u, c);
            canvas.draw_line(pt(3.0, 6.0), pt(13.0, 6.0), lw, c);
            canvas.draw_line(pt(8.0, 6.0), pt(8.0, 10.0), lw, c);
            canvas.draw_line(pt(8.0, 10.0), pt(5.2, 14.2), lw, c);
            canvas.draw_line(pt(8.0, 10.0), pt(10.8, 14.2), lw, c);
        }
        Glyph::Lock => {
            canvas.stroke_rounded_rect(rc(5.2, 2.0, 5.6, 8.0), 2.8 * u, lw, c);
            canvas.fill_rounded_rect(rc(3.5, 7.0, 9.0, 7.5), 1.8 * u, c);
            canvas.fill_circle(pt(8.0, 10.6), 1.1 * u, bg);
        }
        Glyph::Power => {
            canvas.stroke_circle(pt(8.0, 8.8), 5.6 * u, lw, c);
            canvas.fill_rounded_rect(rc(6.4, 1.0, 3.2, 6.2), 1.4 * u, bg);
            canvas.draw_line(pt(8.0, 1.6), pt(8.0, 7.6), lw, c);
        }
        Glyph::Search => {
            canvas.stroke_circle(pt(7.0, 7.0), 4.6 * u, lw, c);
            canvas.draw_line(pt(10.4, 10.4), pt(14.0, 14.0), lw, c);
        }
        Glyph::Plus => {
            canvas.draw_line(pt(8.0, 3.0), pt(8.0, 13.0), lw, c);
            canvas.draw_line(pt(3.0, 8.0), pt(13.0, 8.0), lw, c);
        }
        Glyph::Close => {
            canvas.draw_line(pt(4.0, 4.0), pt(12.0, 12.0), lw, c);
            canvas.draw_line(pt(12.0, 4.0), pt(4.0, 12.0), lw, c);
        }
        Glyph::Check => {
            canvas.draw_line(pt(3.0, 8.5), pt(6.5, 12.0), lw * 1.2, c);
            canvas.draw_line(pt(6.5, 12.0), pt(13.0, 4.5), lw * 1.2, c);
        }
        Glyph::Sun => canvas.draw_sun_icon(r, c),
        Glyph::Gear => canvas.draw_gear_icon(r, c),
    }
}

fn panel_glass_bg(p: &ThemePalette) -> Rgba {
    if p.is_dark {
        Rgba::from_hex(0x0B0E15)
            .mix(p.accent, 0.07)
            .with_alpha(p.surface_elevated.a.clamp(0.40, 0.82))
    } else {
        p.surface_elevated
            .with_alpha(p.surface_elevated.a.clamp(0.50, 0.86))
    }
}

fn draw_panel(canvas: &Canvas<'_>, p: &ThemePalette, panel: Rect) {
    canvas.liquid_pill(panel, 28.0, panel_glass_bg(p), p.accent, p.is_dark);
}

/// Frosted inner card (tiles, list containers) with a faint top sheen.
fn draw_card(canvas: &Canvas<'_>, p: &ThemePalette, rect: Rect, radius: f32, hovered: bool) {
    let (top, bot) = if p.is_dark {
        (Rgba::WHITE.with_alpha(0.085), Rgba::WHITE.with_alpha(0.035))
    } else {
        (Rgba::WHITE.with_alpha(0.55), Rgba::WHITE.with_alpha(0.30))
    };
    canvas.fill_rounded_vgradient(rect, radius, top, bot);
    if hovered {
        canvas.fill_rounded_rect(rect, radius, p.surface_hover);
    }
    canvas.stroke_rounded_rect(
        rect.inset(0.5, 0.5),
        radius,
        1.0,
        if p.is_dark {
            Rgba::WHITE.with_alpha(0.11)
        } else {
            Rgba::BLACK.with_alpha(0.07)
        },
    );
}

fn section_label(canvas: &mut Canvas<'_>, p: &ThemePalette, text: &str, x: f32, y: f32) {
    canvas.draw_text(
        text,
        Rect::new(x, y, 200.0, 16.0),
        10.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_muted,
    );
}

/// Small square footer action (lock / settings / power).
fn footer_icon_button(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    rect: Rect,
    glyph: Glyph,
    action: UiAction,
) {
    let p = state.palette;
    let hov = push_hit(state, rect, action);
    if hov {
        canvas.fill_rounded_rect(rect, rect.h * 0.5, p.surface_hover);
    }
    let bg = if hov {
        panel_glass_bg(&p).mix(p.surface_hover, 0.5)
    } else {
        panel_glass_bg(&p)
    };
    draw_glyph(
        canvas,
        glyph,
        rect.inset(8.0, 8.0),
        p.text_secondary,
        bg.with_alpha(1.0),
    );
}

/// Large pill slider (brightness / volume): returns the hit rect that maps 0–100 %.
#[allow(clippy::too_many_arguments)]
fn draw_pill_slider(
    canvas: &mut Canvas<'_>,
    p: &ThemePalette,
    track: Rect,
    frac: f32,
    fill_l: Rgba,
    fill_r: Rgba,
    active: bool,
    label: &str,
) -> Rect {
    let r = track.h * 0.5;
    draw_well(canvas, p, track, false);
    let frac = frac.clamp(0.0, 1.0);
    let knob_x = track.x + r + (track.w - track.h) * frac;
    let fill = Rect::new(track.x, track.y, (knob_x - track.x) + r, track.h);
    canvas.fill_rounded_hgradient(fill, r, fill_l, fill_r);
    canvas.fill_rounded_vgradient(
        Rect::new(
            fill.x + 4.0,
            fill.y + 2.0,
            (fill.w - 8.0).max(0.0),
            fill.h * 0.45,
        ),
        r * 0.6,
        Rgba::WHITE.with_alpha(0.22),
        Rgba::WHITE.with_alpha(0.0),
    );
    let kc = Point::new(knob_x, track.center().y);
    let kr = if active { r - 3.0 } else { r - 4.5 };
    canvas.fill_circle(
        Point::new(kc.x, kc.y + 1.5),
        kr + 1.0,
        Rgba::BLACK.with_alpha(0.18),
    );
    canvas.fill_circle(kc, kr, Rgba::WHITE.with_alpha(0.92));
    canvas.stroke_circle(kc, kr, 1.0, fill_r.with_alpha(0.6));
    canvas.draw_text(
        label,
        Rect::new(track.right() + 6.0, track.y, 40.0, track.h),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Right,
        p.text_primary,
    );
    Rect::new(track.x + r, track.y - 4.0, track.w - track.h, track.h + 8.0)
}

// ============================================================================
// Quick Settings
// ============================================================================

#[derive(Clone, Copy)]
enum TileIcon {
    Wifi,
    Bluetooth,
    Audio,
    Power,
}

#[allow(clippy::too_many_arguments)]
fn draw_status_tile(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    rect: Rect,
    icon: TileIcon,
    title: &str,
    subtitle: &str,
    on: bool,
    tint: Rgba,
    action: UiAction,
) {
    let p = state.palette;
    let hov = push_hit(state, rect, action);
    draw_card(canvas, &p, rect, 16.0, hov);
    if on {
        canvas.fill_rounded_rect(rect, 16.0, tint.with_alpha(0.14));
        canvas.stroke_rounded_rect(rect.inset(0.5, 0.5), 16.0, 1.0, tint.with_alpha(0.55));
    }
    let badge = Rect::new(rect.x + 11.0, rect.center().y - 15.0, 30.0, 30.0);
    canvas.fill_rounded_rect(
        badge,
        10.0,
        if on {
            tint.with_alpha(0.28)
        } else {
            Rgba::WHITE.with_alpha(0.07)
        },
    );
    let fg = if on {
        tint.mix(Rgba::WHITE, 0.35)
    } else {
        p.text_secondary
    };
    let ir = Rect::new(badge.center().x - 8.0, badge.center().y - 8.0, 16.0, 16.0);
    match icon {
        TileIcon::Wifi => canvas.draw_wifi_icon(ir, fg),
        TileIcon::Bluetooth => canvas.draw_bluetooth_icon(ir, fg),
        TileIcon::Audio => canvas.draw_speaker_icon(ir, state.audio.muted, fg),
        TileIcon::Power => {
            let pct = state.telemetry.battery_percent.unwrap_or(100);
            canvas.draw_battery_icon(
                Rect::new(badge.center().x - 10.0, badge.center().y - 6.0, 20.0, 12.0),
                pct,
                fg,
                if state.telemetry.on_ac_power {
                    p.success
                } else {
                    fg
                },
            );
        }
    }
    canvas.draw_text(
        title,
        Rect::new(rect.x + 50.0, rect.y + 10.0, rect.w - 64.0, 18.0),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        subtitle,
        Rect::new(rect.x + 50.0, rect.y + 28.0, rect.w - 58.0, 16.0),
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );
    canvas.fill_circle(
        Point::new(rect.right() - 12.0, rect.y + 12.0),
        3.0,
        if on {
            p.success
        } else {
            p.text_muted.with_alpha(0.5)
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_round_toggle(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    c: Point,
    glyph: Glyph,
    label: &str,
    active: bool,
    action: UiAction,
) {
    let p = state.palette;
    let r = 21.0;
    let hit = Rect::new(c.x - r - 6.0, c.y - r, r * 2.0 + 12.0, r * 2.0 + 22.0);
    let hov = push_hit(state, hit, action);
    let rect = Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0);
    let glyph_bg;
    if active {
        canvas.fill_circle(c, r + 4.0, p.accent.with_alpha(0.18));
        let top = p.accent.mix(Rgba::WHITE, 0.30);
        let bot = p.accent.mix(Rgba::BLACK, 0.10);
        canvas.fill_rounded_vgradient(rect, r, top, bot);
        canvas.stroke_circle(c, r - 0.5, 1.0, Rgba::WHITE.with_alpha(0.45));
        glyph_bg = p.accent.mix(Rgba::WHITE, 0.15);
    } else {
        draw_card(canvas, &p, rect, r, hov);
        glyph_bg = panel_glass_bg(&p).mix(Rgba::WHITE, 0.08).with_alpha(1.0);
    }
    let fg = if active { Rgba::WHITE } else { p.text_primary };
    draw_glyph(
        canvas,
        glyph,
        Rect::new(c.x - 9.0, c.y - 9.0, 18.0, 18.0),
        fg,
        glyph_bg,
    );
    canvas.draw_text(
        label,
        Rect::new(c.x - 38.0, c.y + r + 4.0, 76.0, 16.0),
        10.0,
        FontWeight::Medium,
        TextAlign::Center,
        p.text_secondary,
    );
}

fn render_quick_settings(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    width: f32,
    y: f32,
    h: f32,
) {
    let p = state.palette;
    let w = 344.0f32.min(width - 24.0);
    let bar = bar_rect(width, 0.0);
    let panel = Rect::new(bar.x.max(BAR_MARGIN), y, w, h);
    state.active_overlay_rect = Some(panel);
    state.volume_scroll_rects.push(panel);
    draw_panel(canvas, &p, panel);

    let pad = 16.0;
    let ix = panel.x + pad;
    let iw = w - pad * 2.0;
    let gap = 10.0;
    let tile_w = (iw - gap) * 0.5;
    let tile_h = 54.0;
    let mut cy = panel.y + pad + 2.0;

    // --- 2×2 status tiles ---------------------------------------------------
    let wifi_on = state.radios.wifi_on;
    let wifi_sub = if !state.radios.wifi_available {
        "Open settings"
    } else if wifi_on {
        "Connected"
    } else {
        "Off"
    };
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix, cy, tile_w, tile_h),
        TileIcon::Wifi,
        "Wi-Fi",
        wifi_sub,
        wifi_on,
        Rgba::from_hex(0x38BDF8),
        UiAction::ToggleWifi,
    );
    let bt_on = state.radios.bluetooth_on;
    let bt_sub = if !state.radios.bluetooth_available {
        "Open settings"
    } else if bt_on {
        "On"
    } else {
        "Off"
    };
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix + tile_w + gap, cy, tile_w, tile_h),
        TileIcon::Bluetooth,
        "Bluetooth",
        bt_sub,
        bt_on,
        Rgba::from_hex(0x60A5FA),
        UiAction::ToggleBluetooth,
    );
    cy += tile_h + gap;
    let audio_sub = if state.audio.muted {
        "Muted".to_string()
    } else {
        format!("Volume {}%", state.audio.volume_percent)
    };
    let audio_on = !state.audio.muted;
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix, cy, tile_w, tile_h),
        TileIcon::Audio,
        "Audio",
        &audio_sub,
        audio_on,
        Rgba::from_hex(0xA78BFA),
        UiAction::ToggleMute,
    );
    let power_sub = match state.telemetry.battery_percent {
        Some(b) if state.telemetry.on_ac_power => format!("Charging \u{2022} {}%", b),
        Some(b) => format!("Battery {}%", b),
        None => "AC power".to_string(),
    };
    let power_on = state.telemetry.on_ac_power;
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix + tile_w + gap, cy, tile_w, tile_h),
        TileIcon::Power,
        "Power",
        &power_sub,
        power_on,
        Rgba::from_hex(0x4ADE80),
        UiAction::OpenSystemUri("ms-settings:powersleep"),
    );
    cy += tile_h + 16.0;

    // --- Brightness + Volume pill sliders -----------------------------------
    let slider_h = 36.0;
    let track_w = iw - 46.0;
    let bri_pct = state.brightness_percent.unwrap_or(80);
    let bri_track = Rect::new(ix, cy, track_w, slider_h);
    let bri_active = state.dragging_brightness_rect.is_some();
    let bri_hit = draw_pill_slider(
        canvas,
        &p,
        bri_track,
        bri_pct as f32 / 100.0,
        Rgba::from_hex(GOLD_DEEP).with_alpha(0.85),
        Rgba::from_hex(GOLD).mix(Rgba::WHITE, 0.25),
        bri_active,
        &format!("{}%", bri_pct),
    );
    state.brightness_slider_rect = Some(bri_hit);
    canvas.draw_sun_icon(
        Rect::new(bri_track.x + 10.0, bri_track.center().y - 8.0, 16.0, 16.0),
        Rgba::WHITE.with_alpha(0.95),
    );
    cy += slider_h + 10.0;

    let vol_frac = if state.audio.muted {
        0.0
    } else {
        state.audio.volume_percent as f32 / 100.0
    };
    let vol_track = Rect::new(ix, cy, track_w, slider_h);
    let vol_active = state.dragging_volume_rect.is_some();
    let vol_lbl = if state.audio.muted {
        "Mute".to_string()
    } else {
        format!("{}%", state.audio.volume_percent)
    };
    let vol_hit = draw_pill_slider(
        canvas,
        &p,
        vol_track,
        vol_frac,
        p.accent.mix(Rgba::BLACK, 0.15).with_alpha(0.85),
        p.accent.mix(Rgba::WHITE, 0.30),
        vol_active,
        &vol_lbl,
    );
    state.volume_slider_rects.push(vol_hit);
    canvas.draw_speaker_icon(
        Rect::new(vol_track.x + 10.0, vol_track.center().y - 7.5, 16.0, 15.0),
        state.audio.muted,
        Rgba::WHITE.with_alpha(0.95),
    );
    cy += slider_h + 22.0;

    // --- 2 × 4 round toggles -------------------------------------------------
    let col_w = iw / 4.0;
    let toggles: [(Glyph, &str, bool, UiAction); 8] = [
        (
            Glyph::Bell,
            "Quiet",
            false,
            UiAction::OpenSystemUri("ms-settings:quiethours"),
        ),
        (
            Glyph::Target,
            "Focus",
            state.focus_running,
            UiAction::ToggleFocusTimer,
        ),
        (Glyph::Moon, "Dark", p.is_dark, UiAction::CycleTheme),
        (
            Glyph::Screenshot,
            "Screenshot",
            false,
            UiAction::OpenSystemUri("ms-screenclip:"),
        ),
        (Glyph::Dropper, "Accent", false, UiAction::CycleAccentPreset),
        (
            Glyph::Sun,
            "Night light",
            false,
            UiAction::OpenSystemUri("ms-settings:nightlight"),
        ),
        (
            Glyph::Cast,
            "Cast",
            false,
            UiAction::OpenSystemUri("ms-settings:project"),
        ),
        (
            Glyph::Accessibility,
            "Accessibility",
            false,
            UiAction::OpenSystemUri("ms-settings:easeofaccess"),
        ),
    ];
    for (i, (glyph, label, active, action)) in toggles.into_iter().enumerate() {
        let col = (i % 4) as f32;
        let row = (i / 4) as f32;
        let c = Point::new(ix + col_w * (col + 0.5), cy + 21.0 + row * 72.0);
        draw_round_toggle(canvas, state, c, glyph, label, active, action);
    }

    // --- Footer: battery ring · lock · settings · power ---------------------
    let fy = panel.bottom() - 50.0;
    canvas.draw_line(
        Point::new(panel.x + 18.0, fy),
        Point::new(panel.right() - 18.0, fy),
        1.0,
        p.border,
    );
    let fcy = fy + 25.0;
    let ring_c = Point::new(ix + 12.0, fcy);
    let (ring_frac, foot_txt) = match state.telemetry.battery_percent {
        Some(b) if state.telemetry.on_ac_power => {
            (b as f32 / 100.0, format!("{}% \u{2022} Charging", b))
        }
        Some(b) => (b as f32 / 100.0, format!("{}% \u{2022} On battery", b)),
        None => (1.0, "Plugged in".to_string()),
    };
    canvas.draw_ring_gauge(
        ring_c,
        10.0,
        ring_frac.max(0.04),
        Rgba::WHITE.with_alpha(0.14),
        p.success,
    );
    canvas.draw_text(
        &foot_txt,
        Rect::new(ix + 30.0, fy, 160.0, 50.0),
        11.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_secondary,
    );
    let bs = 32.0;
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 3.0 - 8.0, fcy - bs * 0.5, bs, bs),
        Glyph::Lock,
        UiAction::LockWorkstation,
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 2.0 - 4.0, fcy - bs * 0.5, bs, bs),
        Glyph::Gear,
        UiAction::ToggleOverlay(ActiveOverlay::Settings),
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs, fcy - bs * 0.5, bs, bs),
        Glyph::Power,
        UiAction::SleepWorkstation,
    );
}

// ============================================================================
// Home: greeting · media · focus timer · Stash / To do / Windows · date + stats
// ============================================================================

fn render_home_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 344.0f32.min(width - 24.0);
    let bar = bar_rect(width, 0.0);
    let panel = Rect::new(
        (bar.right() - w)
            .min(width - BAR_MARGIN - w)
            .max(BAR_MARGIN),
        y,
        w,
        h,
    );
    state.active_overlay_rect = Some(panel);
    draw_panel(canvas, &p, panel);

    let pad = 16.0;
    let ix = panel.x + pad;
    let iw = w - pad * 2.0;
    let mut cy = panel.y + pad + 2.0;
    let st = unsafe { GetLocalTime() };

    // --- Header ----------------------------------------------------------------
    let greeting = match st.wHour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=21 => "Good evening",
        _ => "Good night",
    };
    let first_name = state
        .username
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    canvas.draw_text(
        &format!("{}, {}", greeting, truncate(&first_name, 14)),
        Rect::new(ix, cy, iw - 76.0, 22.0),
        16.0,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    let weekdays = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let wd = weekdays.get(st.wDayOfWeek as usize).copied().unwrap_or("");
    let mon = months
        .get((st.wMonth as usize).saturating_sub(1))
        .copied()
        .unwrap_or("");
    let (time_str, _) = local_clock_strings(state.config.clock_24h, false);
    canvas.draw_text(
        &format!("{}, {} {} \u{2022} {}", wd, mon, st.wDay, time_str),
        Rect::new(ix, cy + 22.0, iw - 76.0, 16.0),
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );
    let chip = Rect::new(panel.right() - pad - 70.0, cy + 4.0, 70.0, 26.0);
    draw_card(canvas, &p, chip, 13.0, false);
    canvas.draw_cpu_icon(
        Rect::new(chip.x + 9.0, chip.center().y - 7.0, 14.0, 14.0),
        Rgba::from_hex(GOLD),
    );
    canvas.draw_text(
        &format!("{:.0}%", state.telemetry.cpu_percent),
        Rect::new(chip.x + 26.0, chip.y, chip.w - 32.0, chip.h),
        11.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        p.text_primary,
    );
    cy += 48.0;

    // --- Media card ------------------------------------------------------------
    let media_r = Rect::new(ix, cy, iw, 76.0);
    draw_card(canvas, &p, media_r, 18.0, false);
    let art_r = Rect::new(media_r.x + 10.0, media_r.y + 10.0, 56.0, 56.0);
    if let Some((art_key, bmp)) = state.media_art.as_ref() {
        canvas.draw_bgra_rounded(*art_key, art_r, 12.0, bmp.size, &bmp.bgra);
    } else {
        canvas.fill_rounded_vgradient(
            art_r,
            12.0,
            p.accent.mix(Rgba::WHITE, 0.15),
            p.accent.mix(Rgba::BLACK, 0.35),
        );
        canvas.draw_music_icon(art_r.inset(18.0, 18.0), Rgba::WHITE.with_alpha(0.9));
    }
    let title = if state.media.title.is_empty() {
        "Nothing playing".to_string()
    } else {
        truncate(&state.media.title, 22)
    };
    let artist = if state.media.artist.is_empty() {
        "Windows media".to_string()
    } else {
        truncate(&state.media.artist, 24)
    };
    let tx = art_r.right() + 10.0;
    let ctrl_w = 92.0;
    let text_w = media_r.right() - ctrl_w - tx;
    canvas.draw_text(
        &title,
        Rect::new(tx, media_r.y + 12.0, text_w, 18.0),
        12.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        &artist,
        Rect::new(tx, media_r.y + 29.0, text_w, 15.0),
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );
    // Mini waveform
    let bars = 16;
    let wave_y = media_r.y + 54.0;
    let bw = (text_w / bars as f32).min(5.0);
    for i in 0..bars {
        let ph = state.visualizer_phase + i as f32 * 0.7;
        let amp = if state.media.is_playing {
            0.35 + 0.65 * (ph.sin() * 0.5 + 0.5) * ((ph * 1.7).cos() * 0.4 + 0.6)
        } else {
            0.18
        };
        let bh = 2.0 + 10.0 * amp;
        canvas.fill_rounded_rect(
            Rect::new(
                tx + i as f32 * bw,
                wave_y - bh * 0.5,
                (bw - 2.0).max(1.5),
                bh,
            ),
            1.0,
            p.accent.mix(Rgba::WHITE, 0.25).with_alpha(0.85),
        );
    }
    // Progress / seek line
    let dur_ms = state.media.duration_ms;
    if dur_ms > 0 {
        let pos = (state.media_pos_ms.round() as u64).min(dur_ms);
        let frac = (pos as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let prog = Rect::new(
            media_r.x + 14.0,
            media_r.bottom() - 4.0,
            media_r.w - 28.0,
            2.0,
        );
        canvas.progress_bar(prog, frac, Rgba::WHITE.with_alpha(0.10), p.accent);
        state.media_seek_rect = Some(Rect::new(prog.x, prog.y - 5.0, prog.w, prog.h + 8.0));
        canvas.draw_text(
            &format!("{} / {}", format_mm_ss(pos), format_mm_ss(dur_ms)),
            Rect::new(media_r.right() - 84.0, media_r.y + 50.0, 72.0, 14.0),
            9.5,
            FontWeight::Medium,
            TextAlign::Right,
            p.text_muted,
        );
    }
    // Transport controls
    let ccy = media_r.y + 30.0;
    let play_c = Point::new(media_r.right() - 46.0, ccy);
    let prev_r = Rect::new(play_c.x - 42.0, ccy - 12.0, 24.0, 24.0);
    let next_r = Rect::new(play_c.x + 18.0, ccy - 12.0, 24.0, 24.0);
    let play_r = Rect::new(play_c.x - 16.0, ccy - 16.0, 32.0, 32.0);
    if push_hit(state, prev_r, UiAction::Media(MediaCommand::Previous)) {
        canvas.fill_circle(prev_r.center(), 12.0, p.surface_hover);
    }
    canvas.draw_prev_icon(prev_r.inset(5.0, 6.0), p.text_primary);
    let play_hov = push_hit(
        state,
        play_r,
        UiAction::Media(MediaCommand::TogglePlayPause),
    );
    canvas.fill_circle(
        play_c,
        16.0,
        if play_hov {
            Rgba::WHITE.with_alpha(0.28)
        } else {
            Rgba::WHITE.with_alpha(0.16)
        },
    );
    canvas.stroke_circle(play_c, 15.5, 1.0, Rgba::WHITE.with_alpha(0.25));
    if state.media.is_playing {
        canvas.draw_pause_icon(play_r.inset(9.0, 9.0), p.text_primary);
    } else {
        canvas.draw_play_icon(play_r.inset(9.0, 9.0), p.text_primary);
    }
    if push_hit(state, next_r, UiAction::Media(MediaCommand::Next)) {
        canvas.fill_circle(next_r.center(), 12.0, p.surface_hover);
    }
    canvas.draw_next_icon(next_r.inset(5.0, 6.0), p.text_primary);
    cy += 76.0 + 10.0;

    // --- Focus timer row -------------------------------------------------------
    let timer_r = Rect::new(ix, cy, iw, 38.0);
    draw_card(canvas, &p, timer_r, 19.0, false);
    let secs = if state.focus_running || state.focus_remaining_secs > 0 {
        state.focus_remaining_secs
    } else {
        state.config.focus_minutes * 60
    };
    let label_r = Rect::new(timer_r.x + 4.0, timer_r.y + 4.0, 112.0, timer_r.h - 8.0);
    let lhov = push_hit(state, label_r, UiAction::ToggleFocusTimer);
    if state.focus_running {
        canvas.fill_rounded_rect(label_r, label_r.h * 0.5, p.accent.with_alpha(0.22));
    } else if lhov {
        canvas.fill_rounded_rect(label_r, label_r.h * 0.5, p.surface_hover);
    }
    canvas.draw_text(
        if state.focus_running {
            "Pause"
        } else {
            "Timer"
        },
        Rect::new(label_r.x + 10.0, label_r.y, 44.0, label_r.h),
        11.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_secondary,
    );
    canvas.draw_mono_text(
        &format!("{:02}:{:02}", secs / 60, secs % 60),
        Rect::new(label_r.x + 50.0, label_r.y, 60.0, label_r.h),
        12.5,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    let presets: [(u32, &str); 3] = [(5, "5 min"), (15, "15 min"), (25, "Focus 25")];
    let mut px = timer_r.right() - 6.0;
    for (mins, lbl) in presets.iter().rev() {
        let pw = if *mins == 25 { 66.0 } else { 52.0 };
        px -= pw;
        let pr = Rect::new(px, timer_r.y + 6.0, pw, timer_r.h - 12.0);
        let sel = state.config.focus_minutes == *mins;
        let hov = push_hit(state, pr, UiAction::SetFocusMinutes(*mins));
        let bg = if sel {
            p.accent.with_alpha(0.30)
        } else if hov {
            p.surface_hover
        } else {
            Rgba::WHITE.with_alpha(0.06)
        };
        canvas.fill_rounded_rect(pr, pr.h * 0.5, bg);
        if sel {
            canvas.stroke_rounded_rect(
                pr.inset(0.5, 0.5),
                pr.h * 0.5,
                1.0,
                p.accent.with_alpha(0.7),
            );
        }
        canvas.draw_text(
            lbl,
            pr,
            10.5,
            FontWeight::Medium,
            TextAlign::Center,
            if sel {
                p.text_primary
            } else {
                p.text_secondary
            },
        );
        px -= 6.0;
    }
    cy += 38.0 + 12.0;

    // --- Tabs ------------------------------------------------------------------
    let counts = [
        state.clipboard_history.len(),
        state.config.todos.iter().filter(|t| !t.done).count(),
        state.windows.len(),
    ];
    let mut tabx = ix;
    for tab in DashboardTab::ALL {
        let label = tab.label();
        let count = counts[tab.index()];
        let tw = 18.0 + label.chars().count() as f32 * 6.4 + if count > 0 { 24.0 } else { 0.0 };
        let tr = Rect::new(tabx, cy, tw, 26.0);
        let active = state.dashboard_tab == tab;
        let hov = push_hit(state, tr, UiAction::SelectDashboardTab(tab));
        if active {
            canvas.fill_rounded_rect(tr, 13.0, p.accent.with_alpha(0.22));
            canvas.stroke_rounded_rect(tr.inset(0.5, 0.5), 13.0, 1.0, p.accent.with_alpha(0.75));
        } else {
            draw_card(canvas, &p, tr, 13.0, hov);
        }
        canvas.draw_text(
            label,
            Rect::new(tr.x + 10.0, tr.y, tr.w - 20.0, tr.h),
            11.0,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Left,
            if active {
                p.text_primary
            } else {
                p.text_secondary
            },
        );
        if count > 0 {
            let bc = Point::new(tr.right() - 14.0, tr.center().y);
            canvas.fill_circle(
                bc,
                8.0,
                if active {
                    p.accent
                } else {
                    Rgba::WHITE.with_alpha(0.14)
                },
            );
            canvas.draw_text(
                &count.min(99).to_string(),
                Rect::new(bc.x - 8.0, bc.y - 8.0, 16.0, 16.0),
                9.0,
                FontWeight::Bold,
                TextAlign::Center,
                if active {
                    Rgba::from_hex(0x0B1014)
                } else {
                    p.text_secondary
                },
            );
        }
        tabx += tw + 8.0;
    }
    cy += 26.0 + 10.0;

    // --- Tab list (4 rows) -------------------------------------------------------
    let row_h = 28.0;
    let list_rows = 4usize;
    match state.dashboard_tab {
        DashboardTab::Stash => {
            let items: Vec<String> = state
                .clipboard_history
                .iter()
                .take(list_rows)
                .cloned()
                .collect();
            if items.is_empty() {
                empty_row(
                    canvas,
                    &p,
                    Rect::new(ix, cy, iw, row_h),
                    "Copied text will appear here",
                );
            }
            for (i, text) in items.iter().enumerate() {
                let rr = Rect::new(ix, cy + i as f32 * (row_h + 4.0), iw, row_h);
                let hov = push_hit(state, rr, UiAction::CopyClipboardItem(i));
                draw_card(canvas, &p, rr, 14.0, hov);
                canvas.fill_circle(Point::new(rr.x + 14.0, rr.center().y), 3.0, p.accent);
                let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                canvas.draw_text(
                    &truncate(&one_line, 42),
                    Rect::new(rr.x + 26.0, rr.y, rr.w - 36.0, rr.h),
                    11.0,
                    FontWeight::Regular,
                    TextAlign::Left,
                    p.text_primary,
                );
            }
        }
        DashboardTab::Todo => {
            let todos: Vec<(usize, String, bool)> = state
                .config
                .todos
                .iter()
                .enumerate()
                .take(list_rows - 1)
                .map(|(i, t)| (i, t.text.clone(), t.done))
                .collect();
            let mut ry = cy;
            for (idx, text, done) in todos {
                let rr = Rect::new(ix, ry, iw, row_h);
                draw_card(canvas, &p, rr, 14.0, false);
                let box_r = Rect::new(rr.x + 8.0, rr.center().y - 8.0, 16.0, 16.0);
                let check_hit = Rect::new(rr.x, rr.y, rr.w - 34.0, rr.h);
                let hov = push_hit(state, check_hit, UiAction::ToggleTodo(idx));
                if done {
                    canvas.fill_circle(box_r.center(), 8.0, p.accent);
                    draw_glyph(
                        canvas,
                        Glyph::Check,
                        box_r.inset(3.0, 3.0),
                        Rgba::from_hex(0x0B1014),
                        p.accent,
                    );
                } else {
                    canvas.stroke_circle(
                        box_r.center(),
                        7.5,
                        1.3,
                        if hov { p.accent } else { p.text_muted },
                    );
                }
                canvas.draw_text(
                    &truncate(&text, 36),
                    Rect::new(rr.x + 32.0, rr.y, rr.w - 70.0, rr.h),
                    11.0,
                    FontWeight::Regular,
                    TextAlign::Left,
                    if done { p.text_muted } else { p.text_primary },
                );
                let del_r = Rect::new(rr.right() - 28.0, rr.y + 4.0, 20.0, 20.0);
                let del_hov = push_hit(state, del_r, UiAction::DeleteTodo(idx));
                if del_hov || rr.contains(state.cursor) {
                    draw_glyph(
                        canvas,
                        Glyph::Close,
                        del_r.inset(4.0, 4.0),
                        if del_hov { p.danger } else { p.text_muted },
                        p.surface_bg,
                    );
                }
                ry += row_h + 4.0;
            }
            // Add-todo row
            let add_r = Rect::new(ix, ry, iw, row_h);
            let hov = push_hit(state, add_r, UiAction::FocusTodoInput);
            draw_card(canvas, &p, add_r, 14.0, hov || state.todo_input_active);
            if state.todo_input_active {
                canvas.stroke_rounded_rect(
                    add_r.inset(0.5, 0.5),
                    14.0,
                    1.0,
                    p.accent.with_alpha(0.7),
                );
            }
            draw_glyph(
                canvas,
                Glyph::Plus,
                Rect::new(add_r.x + 9.0, add_r.center().y - 7.0, 14.0, 14.0),
                p.accent,
                p.surface_bg,
            );
            let (txt, col) = if state.todo_input_active {
                (format!("{}|", state.todo_input), p.text_primary)
            } else {
                ("Add to-do".to_string(), p.text_muted)
            };
            canvas.draw_text(
                &truncate(&txt, 40),
                Rect::new(add_r.x + 32.0, add_r.y, add_r.w - 80.0, add_r.h),
                11.0,
                FontWeight::Regular,
                TextAlign::Left,
                col,
            );
            if state.todo_input_active && !state.todo_input.trim().is_empty() {
                let ok_r = Rect::new(add_r.right() - 50.0, add_r.y + 4.0, 44.0, add_r.h - 8.0);
                let ok_hov = push_hit(state, ok_r, UiAction::AddTodo);
                canvas.fill_rounded_rect(
                    ok_r,
                    ok_r.h * 0.5,
                    if ok_hov {
                        p.accent
                    } else {
                        p.accent.with_alpha(0.35)
                    },
                );
                canvas.draw_text(
                    "Add",
                    ok_r,
                    10.5,
                    FontWeight::SemiBold,
                    TextAlign::Center,
                    p.text_primary,
                );
            }
        }
        DashboardTab::Windows => {
            let wins: Vec<(isize, String, bool)> = state
                .windows
                .iter()
                .take(list_rows)
                .map(|w| (w.hwnd, w.title.clone(), w.is_active))
                .collect();
            if wins.is_empty() {
                empty_row(canvas, &p, Rect::new(ix, cy, iw, row_h), "No open windows");
            }
            for (i, (hwnd, title, active)) in wins.into_iter().enumerate() {
                let rr = Rect::new(ix, cy + i as f32 * (row_h + 4.0), iw, row_h);
                let main_hit = Rect::new(rr.x, rr.y, rr.w - 32.0, rr.h);
                let hov = push_hit(state, main_hit, UiAction::ActivateWindow(hwnd));
                draw_card(canvas, &p, rr, 14.0, hov);
                let icon_r = Rect::new(rr.x + 8.0, rr.center().y - 8.0, 16.0, 16.0);
                if let Some(icon) = state.ensure_window_icon(hwnd) {
                    canvas.draw_bgra_icon(
                        (hwnd as u64) ^ 0x1000_0000,
                        icon_r,
                        icon.size,
                        &icon.bgra,
                    );
                } else {
                    canvas.fill_rounded_rect(icon_r, 4.0, p.accent_soft);
                }
                canvas.draw_text(
                    &truncate(&title, 38),
                    Rect::new(rr.x + 32.0, rr.y, rr.w - 70.0, rr.h),
                    11.0,
                    if active {
                        FontWeight::SemiBold
                    } else {
                        FontWeight::Regular
                    },
                    TextAlign::Left,
                    p.text_primary,
                );
                let close_r = Rect::new(rr.right() - 28.0, rr.y + 4.0, 20.0, 20.0);
                let ch = push_hit(state, close_r, UiAction::CloseWindow(hwnd));
                draw_glyph(
                    canvas,
                    Glyph::Close,
                    close_r.inset(4.5, 4.5),
                    if ch { p.danger } else { p.text_muted },
                    p.surface_bg,
                );
            }
        }
    }
    cy += list_rows as f32 * (row_h + 4.0) + 6.0;

    // --- Bottom: date tile + system rows ----------------------------------------
    let bottom_h = (panel.bottom() - pad - cy).max(70.0);
    let date_r = Rect::new(ix, cy, 78.0, bottom_h);
    draw_card(canvas, &p, date_r, 18.0, false);
    let band = Rect::new(date_r.x, date_r.y, date_r.w, 24.0);
    canvas.fill_rounded_rect(band, 18.0, p.accent.with_alpha(0.55));
    canvas.fill_rounded_rect(
        Rect::new(band.x, band.y + 12.0, band.w, 12.0),
        0.0,
        p.accent.with_alpha(0.55),
    );
    canvas.draw_text(
        &mon.to_uppercase(),
        band,
        11.0,
        FontWeight::Bold,
        TextAlign::Center,
        Rgba::WHITE,
    );
    canvas.draw_text(
        &st.wDay.to_string(),
        Rect::new(date_r.x, band.bottom(), date_r.w, date_r.h - band.h),
        28.0,
        FontWeight::Bold,
        TextAlign::Center,
        p.text_primary,
    );

    let up_mins = unsafe { GetTickCount64() } / 60_000;
    let rows: [(&str, String, f32, Rgba); 3] = [
        (
            "CPU",
            format!("{:.0}%", state.telemetry.cpu_percent),
            state.telemetry.cpu_percent / 100.0,
            Rgba::from_hex(GOLD),
        ),
        (
            "RAM",
            format!("{:.0}%", state.telemetry.ram_percent),
            state.telemetry.ram_percent / 100.0,
            p.accent,
        ),
        (
            "Up",
            format!("{}h {}m", up_mins / 60, up_mins % 60),
            (state.telemetry.disk_percent / 100.0).clamp(0.0, 1.0),
            p.success,
        ),
    ];
    let rx = date_r.right() + 10.0;
    let rw = panel.right() - pad - rx;
    let rgap = 6.0;
    let rh = ((bottom_h - rgap * 2.0) / 3.0).min(28.0);
    for (i, (tag, val, frac, col)) in rows.into_iter().enumerate() {
        let rr = Rect::new(rx, cy + i as f32 * (rh + rgap), rw, rh);
        draw_card(canvas, &p, rr, rh * 0.5, false);
        let tag_r = Rect::new(rr.x + 4.0, rr.y + 4.0, 40.0, rr.h - 8.0);
        canvas.fill_rounded_rect(tag_r, tag_r.h * 0.5, col.with_alpha(0.22));
        canvas.draw_text(
            tag,
            tag_r,
            10.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            col.mix(Rgba::WHITE, 0.3),
        );
        let bar_r = Rect::new(tag_r.right() + 10.0, rr.center().y - 2.0, rr.w - 116.0, 4.0);
        if i < 2 {
            canvas.progress_bar(bar_r, frac, Rgba::WHITE.with_alpha(0.10), col);
        } else {
            canvas.draw_text(
                "Uptime",
                Rect::new(bar_r.x, rr.y, bar_r.w, rr.h),
                10.5,
                FontWeight::Regular,
                TextAlign::Left,
                p.text_muted,
            );
        }
        canvas.draw_text(
            &val,
            Rect::new(rr.right() - 60.0, rr.y, 52.0, rr.h),
            11.0,
            FontWeight::SemiBold,
            TextAlign::Right,
            p.text_primary,
        );
    }
}

fn empty_row(canvas: &mut Canvas<'_>, p: &ThemePalette, rect: Rect, text: &str) {
    draw_card(canvas, p, rect, 14.0, false);
    canvas.draw_text(
        text,
        rect,
        11.0,
        FontWeight::Regular,
        TextAlign::Center,
        p.text_muted,
    );
}

// ============================================================================
// Start: search · pinned grid · all apps grid · profile footer
// ============================================================================

fn draw_app_tile(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    tile: Rect,
    app_idx: usize,
    name: &str,
) {
    let p = state.palette;
    let hov = push_hit(state, tile, UiAction::LaunchApp(app_idx));
    if hov {
        canvas.fill_rounded_rect(tile, 14.0, p.surface_hover);
    }
    let sq = 46.0;
    let sq_r = Rect::new(tile.center().x - sq * 0.5, tile.y + 4.0, sq, sq);
    draw_card(canvas, &p, sq_r, 14.0, false);
    let icon_sz = if hov { 30.0 } else { 28.0 };
    let icon_r = Rect::new(
        sq_r.center().x - icon_sz * 0.5,
        sq_r.center().y - icon_sz * 0.5,
        icon_sz,
        icon_sz,
    );
    if let Some(icon) = state.ensure_app_icon(app_idx) {
        canvas.draw_bgra_icon(
            (app_idx as u64) ^ 0x2000_0000,
            icon_r,
            icon.size,
            &icon.bgra,
        );
    } else {
        canvas.fill_rounded_rect(icon_r, 8.0, p.accent_soft);
        let initial = name
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('A')
            .to_ascii_uppercase()
            .to_string();
        canvas.draw_text(
            &initial,
            icon_r,
            13.0,
            FontWeight::Bold,
            TextAlign::Center,
            p.accent,
        );
    }
    canvas.draw_text(
        &truncate(name, 11),
        Rect::new(tile.x, sq_r.bottom() + 4.0, tile.w, 16.0),
        10.0,
        FontWeight::Regular,
        TextAlign::Center,
        p.text_primary,
    );
}

fn render_start_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 372.0f32.min(width - 24.0);
    let panel = Rect::new((width - w) * 0.5, y, w, h);
    state.active_overlay_rect = Some(panel);
    draw_panel(canvas, &p, panel);

    let pad = 18.0;
    let ix = panel.x + pad;
    let iw = w - pad * 2.0;

    // --- Search pill -----------------------------------------------------------
    let search_box = Rect::new(ix, panel.y + pad, iw, 38.0);
    draw_well(canvas, &p, search_box, false);
    if !state.search_query.is_empty() {
        canvas.stroke_rounded_rect(
            search_box.inset(0.5, 0.5),
            19.0,
            1.0,
            p.accent.with_alpha(0.6),
        );
    }
    draw_glyph(
        canvas,
        Glyph::Search,
        Rect::new(search_box.x + 13.0, search_box.center().y - 7.5, 15.0, 15.0),
        p.text_secondary,
        p.surface_bg,
    );
    let search_text = if state.search_query.is_empty() {
        "Search apps, files and the web".to_string()
    } else {
        format!("{}|", state.search_query)
    };
    canvas.draw_text(
        &search_text,
        Rect::new(
            search_box.x + 36.0,
            search_box.y,
            search_box.w - 48.0,
            search_box.h,
        ),
        12.5,
        FontWeight::Regular,
        TextAlign::Left,
        if state.search_query.is_empty() {
            p.text_muted
        } else {
            p.text_primary
        },
    );

    let footer_h = 54.0;
    let body_bottom = panel.bottom() - footer_h - 4.0;
    let mut cy = search_box.bottom() + 14.0;

    if let Some(val) = calc::evaluate(&state.search_query) {
        let calc_rect = Rect::new(ix, cy, iw, 38.0);
        draw_card(canvas, &p, calc_rect, 14.0, false);
        canvas.stroke_rounded_rect(
            calc_rect.inset(0.5, 0.5),
            14.0,
            1.0,
            p.accent.with_alpha(0.45),
        );
        canvas.draw_mono_text(
            &format!("= {}", calc::format_number(val)),
            calc_rect.inset(14.0, 0.0),
            15.0,
            FontWeight::Bold,
            TextAlign::Left,
            p.accent,
        );
        cy += 46.0;
    }

    let query = state.search_query.trim().to_string();
    let cols = 4usize;
    let tile_w = iw / cols as f32;
    let tile_h = 76.0;
    if query.is_empty() {
        // Pinned
        section_label(canvas, &p, "PINNED", ix + 2.0, cy);
        canvas.draw_text(
            &format!("{} apps", state.apps.len()),
            Rect::new(panel.right() - pad - 80.0, cy, 80.0, 16.0),
            10.0,
            FontWeight::Medium,
            TextAlign::Right,
            p.text_muted,
        );
        cy += 20.0;
        let pinned_count = state.apps.len().min(8);
        let pinned: Vec<(usize, String)> = state
            .apps
            .iter()
            .enumerate()
            .take(pinned_count)
            .map(|(i, a)| (i, a.name.clone()))
            .collect();
        for (slot, (app_idx, name)) in pinned.into_iter().enumerate() {
            let tile = Rect::new(
                ix + (slot % cols) as f32 * tile_w,
                cy + (slot / cols) as f32 * tile_h,
                tile_w,
                tile_h - 4.0,
            );
            draw_app_tile(canvas, state, tile, app_idx, &name);
        }
        cy += pinned_count.div_ceil(cols).max(1) as f32 * tile_h + 8.0;

        // All apps
        if state.apps.len() > pinned_count && cy + tile_h < body_bottom {
            section_label(canvas, &p, "ALL APPS", ix + 2.0, cy);
            cy += 20.0;
            let rows_fit = (((body_bottom - cy) / tile_h).floor() as usize).max(1);
            let more: Vec<(usize, String)> = state
                .apps
                .iter()
                .enumerate()
                .skip(pinned_count)
                .take(rows_fit * cols)
                .map(|(i, a)| (i, a.name.clone()))
                .collect();
            for (slot, (app_idx, name)) in more.into_iter().enumerate() {
                let tile = Rect::new(
                    ix + (slot % cols) as f32 * tile_w,
                    cy + (slot / cols) as f32 * tile_h,
                    tile_w,
                    tile_h - 4.0,
                );
                draw_app_tile(canvas, state, tile, app_idx, &name);
            }
        }
    } else {
        let ranked: Vec<(usize, String)> = search::rank_apps(&state.apps, &query, 9)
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
            empty_row(
                canvas,
                &p,
                Rect::new(ix, cy + 6.0, iw, 34.0),
                "No matching applications found",
            );
        }
        for (rank_i, (app_idx, name)) in ranked.into_iter().enumerate() {
            if cy + 38.0 > body_bottom {
                break;
            }
            let row = Rect::new(ix, cy, iw, 36.0);
            let hov = push_hit(state, row, UiAction::LaunchApp(app_idx));
            draw_card(canvas, &p, row, 18.0, hov);
            if rank_i == 0 {
                canvas.stroke_rounded_rect(
                    row.inset(0.5, 0.5),
                    18.0,
                    1.0,
                    p.accent.with_alpha(0.6),
                );
            }
            let icon_r = Rect::new(row.x + 10.0, row.center().y - 10.0, 20.0, 20.0);
            if let Some(icon) = state.ensure_app_icon(app_idx) {
                canvas.draw_bgra_icon(
                    (app_idx as u64) ^ 0x2000_0000,
                    icon_r,
                    icon.size,
                    &icon.bgra,
                );
            } else {
                canvas.fill_rounded_rect(icon_r, 6.0, p.accent_soft);
            }
            canvas.draw_text(
                &truncate(&name, 40),
                Rect::new(row.x + 40.0, row.y, row.w - 50.0, row.h),
                12.5,
                if rank_i == 0 {
                    FontWeight::SemiBold
                } else {
                    FontWeight::Medium
                },
                TextAlign::Left,
                p.text_primary,
            );
            cy += 40.0;
        }
    }

    // --- Footer ----------------------------------------------------------------
    let fy = panel.bottom() - footer_h;
    canvas.draw_line(
        Point::new(panel.x + 18.0, fy),
        Point::new(panel.right() - 18.0, fy),
        1.0,
        p.border,
    );
    let fcy = fy + footer_h * 0.5;
    let av = Point::new(ix + 14.0, fcy);
    canvas.fill_circle(av, 15.0, p.accent.mix(Rgba::WHITE, 0.15));
    canvas.stroke_circle(av, 15.0, 1.0, Rgba::WHITE.with_alpha(0.35));
    canvas.draw_text(
        &state.user_initial,
        Rect::new(av.x - 15.0, av.y - 15.0, 30.0, 30.0),
        13.0,
        FontWeight::Bold,
        TextAlign::Center,
        Rgba::WHITE,
    );
    canvas.draw_text(
        &truncate(&state.username, 22),
        Rect::new(ix + 38.0, fy, 180.0, footer_h),
        12.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    let bs = 32.0;
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 3.0 - 8.0, fcy - bs * 0.5, bs, bs),
        Glyph::Lock,
        UiAction::LockWorkstation,
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 2.0 - 4.0, fcy - bs * 0.5, bs, bs),
        Glyph::Gear,
        UiAction::ToggleOverlay(ActiveOverlay::Settings),
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs, fcy - bs * 0.5, bs, bs),
        Glyph::Power,
        UiAction::ToggleOverlay(ActiveOverlay::QuickSettings),
    );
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
    state.active_overlay_rect = Some(panel);
    canvas.liquid_pill(panel, 22.0, p.surface_elevated, p.accent, p.is_dark);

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
        // Reserve top region for live DWM window thumbnail preview
        let thumb_slot = Rect::new(rect.x + 8.0, rect.y + 6.0, rect.w - 16.0, rect.h - 32.0);
        state.switcher_thumb_slots.push((hwnd, thumb_slot));
        let footer = Rect::new(rect.x + 8.0, rect.bottom() - 24.0, rect.w - 16.0, 20.0);
        let mut label_r = footer;
        if let Some(icon) = state.ensure_window_icon(hwnd) {
            let icon_r = Rect::new(footer.x, footer.y + 2.0, 16.0, 16.0);
            canvas.draw_bgra_icon((hwnd as u64) ^ 0x1000_0000, icon_r, icon.size, &icon.bgra);
            label_r = Rect::new(
                footer.x + 22.0,
                footer.y,
                (footer.w - 22.0).max(0.0),
                footer.h,
            );
        }
        canvas.draw_text(
            &title,
            label_r,
            11.5,
            FontWeight::Medium,
            TextAlign::Left,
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
    state.active_overlay_rect = Some(panel);
    canvas.liquid_pill(panel, 22.0, p.surface_elevated, p.accent, p.is_dark);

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

fn render_settings_panel(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    width: f32,
    y: f32,
    h: f32,
) {
    let p = state.palette;
    let w = 512.0f32.min(width - 24.0);
    let bar = bar_rect(width, 0.0);
    let panel = Rect::new(
        (bar.right() - w)
            .min(width - BAR_MARGIN - w)
            .max(BAR_MARGIN),
        y,
        w,
        h,
    );
    state.active_overlay_rect = Some(panel);
    draw_panel(canvas, &p, panel);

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

    // Segmented 5-Tab Bar with spring-sliding active pill
    let tab_bar = Rect::new(panel.x + 16.0, panel.y + 42.0, w - 32.0, 32.0);
    canvas.fill_rounded_rect(tab_bar, 10.0, p.surface_bg);
    let tab_w = (tab_bar.w - 8.0) / (SettingsTab::ALL.len() as f32);
    let tab_pos = if state.config.dock_magnification {
        state.settings_tab_spring.value()
    } else {
        state.settings_tab.index() as f32
    };
    let active_pill = Rect::new(
        tab_bar.x + 4.0 + tab_pos * tab_w,
        tab_bar.y + 3.0,
        tab_w,
        tab_bar.h - 6.0,
    );
    canvas.fill_rounded_rect(active_pill, 8.0, p.surface_active);
    canvas.stroke_rounded_rect(active_pill, 8.0, 1.0, p.accent.with_alpha(0.65));

    for (idx, tab) in SettingsTab::ALL.iter().copied().enumerate() {
        let tr = Rect::new(
            tab_bar.x + 4.0 + (idx as f32) * tab_w,
            tab_bar.y + 3.0,
            tab_w,
            tab_bar.h - 6.0,
        );
        let active = state.settings_tab == tab;
        let hov = push_hit(state, tr, UiAction::SelectSettingsTab(tab));
        if hov && !active {
            canvas.fill_rounded_rect(tr, 8.0, p.surface_hover);
        }
        canvas.draw_text(
            tab.label(),
            tr,
            11.5,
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
                Rect::new(content_x, cy, content_w, 36.0),
                "Bar Position",
                match state.config.bar_edge {
                    BarEdge::Bottom => "Bottom",
                    BarEdge::Top => "Top",
                },
                UiAction::ToggleBarEdge,
            );
            cy += 42.0;
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Auto-hide Bar",
                state.config.auto_hide,
                UiAction::ToggleAutoHide,
            );
            cy += 42.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Clock Format",
                if state.config.clock_24h {
                    "24-Hour"
                } else {
                    "12-Hour"
                },
                UiAction::ToggleClock24h,
            );
            cy += 42.0;
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Show Seconds in Clock",
                state.config.show_seconds,
                UiAction::ToggleShowSeconds,
            );
            cy += 42.0;
            let focus_val = format!("{} min", state.config.focus_minutes);
            draw_stepper_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Focus Timer Default",
                &focus_val,
                UiAction::AdjustFocusMinutes(-5),
                UiAction::AdjustFocusMinutes(5),
            );
            cy += 42.0;
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Start with Windows",
                state.config.launch_on_startup,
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
                Rect::new(content_x, cy, content_w, 36.0),
                "Theme Mode",
                theme_lbl,
                UiAction::CycleTheme,
            );
            cy += 42.0;
            let surf_lbl = match state.config.surface {
                SurfaceStyle::Glass => "Acrylic Glass",
                SurfaceStyle::Tonal => "Mica Tonal",
            };
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Surface Material",
                surf_lbl,
                UiAction::ToggleSurfaceStyle,
            );
            cy += 42.0;
            let acc_row = Rect::new(content_x, cy, content_w, 36.0);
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
                Point::new(acc_row.right() - 108.0, acc_row.center().y),
                6.0,
                p.accent,
            );
            canvas.draw_text(
                state.config.accent_preset.label(),
                Rect::new(acc_row.right() - 96.0, acc_row.y, 84.0, acc_row.h),
                12.0,
                FontWeight::SemiBold,
                TextAlign::Right,
                p.accent,
            );
            cy += 42.0;
            let op_val = format!("{}%", state.config.glass_opacity);
            draw_stepper_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Glass Opacity",
                &op_val,
                UiAction::AdjustGlassOpacity(-10),
                UiAction::AdjustGlassOpacity(10),
            );
            cy += 44.0;
            canvas.progress_bar(
                Rect::new(content_x + 4.0, cy, content_w - 8.0, 7.0),
                (state.config.glass_opacity.saturating_sub(30) as f32) / 70.0,
                p.surface_bg,
                p.accent,
            );
            cy += 20.0;
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Overlay Spring Motion",
                state.config.overlay_animations,
                UiAction::ToggleOverlayAnimations,
            );
            cy += 42.0;
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Dock Hover Lift & Tabs",
                state.config.dock_magnification,
                UiAction::ToggleDockMagnification,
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
                draw_toggle_row(
                    canvas,
                    state,
                    Rect::new(content_x, cy, content_w, 36.0),
                    label,
                    enabled,
                    action,
                );
                cy += 42.0;
            }
        }
        SettingsTab::System => {
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Wi-Fi Radio",
                state.radios.wifi_on,
                UiAction::ToggleWifi,
            );
            cy += 42.0;
            draw_toggle_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Bluetooth Radio",
                state.radios.bluetooth_on,
                UiAction::ToggleBluetooth,
            );
            cy += 42.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Wi-Fi & Network Settings",
                "Open ↗",
                UiAction::OpenSystemUri("ms-settings:network-wifi"),
            );
            cy += 42.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Bluetooth & Paired Devices",
                "Open ↗",
                UiAction::OpenSystemUri("ms-settings:bluetooth"),
            );
            cy += 42.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Display, Brightness & Night Light",
                "Open ↗",
                UiAction::OpenSystemUri("ms-settings:display"),
            );
            cy += 42.0;
            draw_setting_row(
                canvas,
                state,
                Rect::new(content_x, cy, content_w, 36.0),
                "Sound & Output Devices",
                "Open ↗",
                UiAction::OpenSystemUri("ms-settings:sound"),
            );
        }
        SettingsTab::Shortcuts => {
            if state.trial_mode {
                draw_setting_row(
                    canvas,
                    state,
                    Rect::new(content_x, cy, content_w, 36.0),
                    "Global Keyboard Shortcuts",
                    "Paused (--try)",
                    UiAction::ToggleHotkeys,
                );
            } else {
                draw_toggle_row(
                    canvas,
                    state,
                    Rect::new(content_x, cy, content_w, 36.0),
                    "Global Keyboard Shortcuts",
                    state.config.hotkeys_enabled,
                    UiAction::ToggleHotkeys,
                );
            }
            cy += 44.0;

            let shortcuts = [
                ("Start & Instant Search", "Alt + Space"),
                ("Clipboard History", "Ctrl + Shift + V"),
                ("Live Window Switcher", "Ctrl + Shift + Tab"),
                ("Close Active Overlay", "Esc"),
                ("Cycle Switcher Windows", "Tab / Enter"),
                ("Adjust Volume (Status/Pill)", "Mouse Wheel"),
                ("Close Dock Window", "Middle Click"),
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
    let taskbar_lbl = if !state.trial_mode && state.taskbar_restored {
        "Hide Taskbar"
    } else {
        "Restore Taskbar"
    };
    draw_button(
        canvas,
        state,
        Rect::new(content_x + bw + 8.0, fy, bw, 30.0),
        taskbar_lbl,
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

fn draw_toggle_row(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    row: Rect,
    label: &str,
    enabled: bool,
    action: UiAction,
) {
    let p = state.palette;
    let hov = push_hit(state, row, action);
    canvas.fill_rounded_rect(row, 10.0, if hov { p.surface_hover } else { p.surface_bg });
    canvas.draw_text(
        label,
        Rect::new(row.x + 12.0, row.y, row.w - 76.0, row.h),
        12.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_primary,
    );
    let sw = Rect::new(row.right() - 48.0, row.center().y - 10.0, 36.0, 20.0);
    canvas.draw_toggle_switch(sw, enabled, Rgba::WHITE.with_alpha(0.10), p.accent);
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
        Rect::new(row.x + 12.0, row.y, row.w * 0.62, row.h),
        12.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_primary,
    );
    let badge_w = ((value.chars().count() as f32) * 7.4 + 20.0).clamp(62.0, 126.0);
    let badge_r = Rect::new(
        row.right() - badge_w - 8.0,
        row.center().y - 11.0,
        badge_w,
        22.0,
    );
    canvas.fill_rounded_rect(badge_r, 8.0, p.accent_soft);
    canvas.draw_text(
        value,
        badge_r,
        11.5,
        FontWeight::SemiBold,
        TextAlign::Center,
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
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let wd = weekdays
        .get(st.wDayOfWeek as usize)
        .copied()
        .unwrap_or("Mon");
    let date = format!("{} {}", wd, st.wDay);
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

fn format_mm_ss(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{}:{:02}", mins, secs)
}
