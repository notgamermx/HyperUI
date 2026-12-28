//! Direct2D/DirectWrite UI views for HyperUI:
//! Floating glass bar, central morphing pill, Home panel, Start/Search,
//! Alt+Tab switcher, Win+V clipboard, Quick Settings, and Settings.

use hyperui_render::{Canvas, FontWeight, TextAlign};
use hyperui_theme::{Point, Rect, Rgba, SurfaceStyle, ThemeMode};
use hyperui_win32::media::MediaCommand;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};

use crate::calc;
use crate::config::BarEdge;
use crate::search;
use crate::state::{ActiveOverlay, AppState, DashboardTab, HitTarget, SettingsTab, UiAction};

pub const BAR_HEIGHT: f32 = 44.0;
pub const BAR_MARGIN: f32 = 12.0;
pub const OVERLAY_GAP: f32 = 12.0;

/// Compute the current overlay panel height (logical px) for host window sizing.
pub fn active_overlay_height(overlay: ActiveOverlay) -> f32 {
    match overlay {
        ActiveOverlay::None => 0.0,
        ActiveOverlay::Home => 368.0,
        ActiveOverlay::Start => 360.0,
        ActiveOverlay::Switcher => 260.0,
        ActiveOverlay::Clipboard => 320.0,
        ActiveOverlay::QuickSettings => 376.0,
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
        let origin_x = match active_ov {
            ActiveOverlay::QuickSettings => width - BAR_MARGIN - 170.0,
            ActiveOverlay::Settings => width - BAR_MARGIN - 240.0,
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

fn render_bar(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32) {
    let p = state.palette;
    let h = BAR_HEIGHT;
    let r_pill = h * 0.5;
    let gap = 10.0;

    // Liquid-glass pill tint (slightly more translucent & wallpaper-tinted than flat cards)
    let pill_bg = if p.is_dark {
        Rgba::from_hex(0x0B1014)
            .mix(p.accent, 0.14)
            .with_alpha((p.surface_bg.a * 0.88).clamp(0.56, 0.82))
    } else {
        p.surface_bg.with_alpha((p.surface_bg.a * 0.90).clamp(0.68, 0.88))
    };

    // Determine widths of the centered floating capsules
    let show_cpu = state.config.show_telemetry;
    let show_center = state.config.show_media_pill;
    let show_clip = state.config.show_clipboard_btn;
    let show_orb = state.config.show_switcher_btn;

    let cpu_w = if show_cpu { 138.0 } else { 0.0 };
    let status_w = if state.config.show_clock_date {
        244.0
    } else {
        196.0
    };
    let center_w = if show_center {
        let extra = state.pill_expand.value() * 28.0;
        (248.0 + extra).min(width * 0.24)
    } else {
        0.0
    };
    let max_dock_apps = if state.config.show_apps_island {
        state.windows.len().min(7)
    } else {
        0
    };
    let dock_w = 14.0 + 34.0 + (max_dock_apps as f32) * 38.0 + 34.0 + 12.0;
    let clip_w = if show_clip { h } else { 0.0 };
    let orb_w = if show_orb { h } else { 0.0 };

    let mut pill_widths = Vec::with_capacity(6);
    if show_cpu {
        pill_widths.push(cpu_w);
    }
    pill_widths.push(status_w);
    if show_center {
        pill_widths.push(center_w);
    }
    pill_widths.push(dock_w);
    if show_clip {
        pill_widths.push(clip_w);
    }
    if show_orb {
        pill_widths.push(orb_w);
    }

    let total_w: f32 = pill_widths.iter().sum::<f32>()
        + gap * (pill_widths.len().saturating_sub(1) as f32);
    let mut x = ((width - total_w) * 0.5).max(BAR_MARGIN);

    // -------------------------------------------------------------------------
    // PILL 1: CPU Sparkline Capsule ( [chip] 41% ~~~ )
    // -------------------------------------------------------------------------
    if show_cpu {
        let cpu_rect = Rect::new(x, y, cpu_w, h);
        state.interactive_regions.push(cpu_rect);
        let hov = push_hit(state, cpu_rect, UiAction::ToggleOverlay(ActiveOverlay::Home));
        let bg = if hov {
            pill_bg.mix(p.accent, 0.14)
        } else {
            pill_bg
        };
        canvas.liquid_pill(cpu_rect, r_pill, bg, p.accent, p.is_dark);

        // Microchip icon
        canvas.draw_cpu_icon(
            Rect::new(cpu_rect.x + 14.0, y + (h - 16.0) * 0.5, 16.0, 16.0),
            p.text_secondary,
        );
        // CPU %
        let cpu_label = format!("{:>2.0}%", state.telemetry.cpu_percent);
        canvas.draw_text(
            &cpu_label,
            Rect::new(cpu_rect.x + 33.0, y, 36.0, h),
            12.5,
            FontWeight::SemiBold,
            TextAlign::Left,
            p.text_primary,
        );
        // Live glowing CPU sparkline
        canvas.draw_sparkline(
            Rect::new(cpu_rect.x + 71.0, y + 11.0, cpu_w - 86.0, h - 22.0),
            &state.cpu_history,
            p.accent,
        );

        x += cpu_w + gap;
    }

    // -------------------------------------------------------------------------
    // PILL 2: System Status & Clock Capsule ( Wi-Fi | Vol | Bat 78% | Mon 28 12:54 )
    // -------------------------------------------------------------------------
    {
        let status_rect = Rect::new(x, y, status_w, h);
        state.interactive_regions.push(status_rect);
        state.volume_scroll_rects.push(status_rect);
        let hov = push_hit(
            state,
            status_rect,
            UiAction::ToggleOverlay(ActiveOverlay::QuickSettings),
        );
        let bg = if state.overlay == ActiveOverlay::QuickSettings {
            pill_bg.mix(p.accent, 0.18)
        } else if hov {
            pill_bg.mix(p.accent, 0.10)
        } else {
            pill_bg
        };
        canvas.liquid_pill(status_rect, r_pill, bg, p.accent, p.is_dark);

        let mut sx = status_rect.x + 16.0;
        // Wi-Fi icon (dimmed + slash if Wi-Fi radio is off)
        let wifi_r = Rect::new(sx, y + (h - 15.0) * 0.5, 16.0, 15.0);
        let wifi_off = state.radios.wifi_available && !state.radios.wifi_on;
        canvas.draw_wifi_icon(
            wifi_r,
            if wifi_off {
                p.text_muted
            } else {
                p.text_secondary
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
        sx += 22.0;

        // Speaker icon
        canvas.draw_speaker_icon(
            Rect::new(sx, y + (h - 15.0) * 0.5, 16.0, 15.0),
            state.audio.muted,
            if state.audio.muted {
                p.text_muted
            } else {
                p.text_secondary
            },
        );
        sx += 22.0;

        // Battery (laptop) or RAM (desktop)
        if let Some(bat) = state.telemetry.battery_percent {
            let bat_fill = if state.telemetry.on_ac_power {
                p.success
            } else if bat <= 20 {
                p.danger
            } else {
                p.text_primary
            };
            canvas.draw_battery_icon(
                Rect::new(sx, y + (h - 12.0) * 0.5, 19.0, 12.0),
                bat,
                p.text_secondary,
                bat_fill,
            );
            sx += 22.0;
            canvas.draw_text(
                &format!("{}%", bat),
                Rect::new(sx, y, 32.0, h),
                12.0,
                FontWeight::Medium,
                TextAlign::Left,
                p.text_secondary,
            );
            sx += 36.0;
        } else {
            canvas.draw_text(
                &format!("RAM {:.0}%", state.telemetry.ram_percent),
                Rect::new(sx, y, 54.0, h),
                11.5,
                FontWeight::Medium,
                TextAlign::Left,
                p.text_secondary,
            );
            sx += 58.0;
        }

        // Date + Bold Time (right-aligned inside status capsule)
        let (time_str, date_str) =
            local_clock_strings(state.config.clock_24h, state.config.show_seconds);
        let right_pad = status_rect.right() - 16.0;
        let time_w = if state.config.show_seconds { 62.0 } else { 44.0 };
        let time_rect = Rect::new(right_pad - time_w, y, time_w, h);
        canvas.draw_text(
            &time_str,
            time_rect,
            13.0,
            FontWeight::Bold,
            TextAlign::Right,
            p.text_primary,
        );
        if state.config.show_clock_date && time_rect.x - sx > 36.0 {
            let date_rect = Rect::new(sx, y, (time_rect.x - sx - 6.0).max(0.0), h);
            canvas.draw_text(
                &date_str,
                date_rect,
                12.0,
                FontWeight::Regular,
                TextAlign::Right,
                p.text_secondary,
            );
        }

        x += status_w + gap;
    }

    // -------------------------------------------------------------------------
    // PILL 3: Center Morphing Pill (Volume Slider OR Active Media / Focus Card)
    // -------------------------------------------------------------------------
    if show_center {
        let pill_rect = Rect::new(x, y, center_w, h);
        state.interactive_regions.push(pill_rect);
        state.volume_scroll_rects.push(pill_rect);

        let focus_alert = state.is_focus_alert_active();
        let show_media_card = focus_alert
            || state.focus_running
            || (state.media.has_session && state.media.is_playing && !state.media.title.is_empty());

        if show_media_card {
            // Now Playing / Focus Card
            let card_action = if focus_alert {
                UiAction::DismissFocusAlert
            } else {
                UiAction::ToggleOverlay(ActiveOverlay::Home)
            };
            let hov = push_hit(state, pill_rect, card_action);
            let tint = if focus_alert { p.success } else { p.accent };
            let bg = if focus_alert {
                pill_bg.mix(p.success, if hov { 0.34 } else { 0.24 })
            } else if state.overlay == ActiveOverlay::Home || hov {
                pill_bg.mix(p.accent, 0.22)
            } else {
                pill_bg.mix(p.accent, 0.10)
            };
            canvas.liquid_pill(pill_rect, r_pill, bg, tint, p.is_dark);

            // Glowing circular accent badge on left (or mini album art when playing music!)
            let badge_c = Point::new(pill_rect.x + 22.0, pill_rect.center().y);
            if focus_alert {
                canvas.fill_circle(badge_c, 13.5, p.success);
                canvas.draw_text(
                    "✓",
                    Rect::new(badge_c.x - 10.0, badge_c.y - 10.0, 20.0, 20.0),
                    13.0,
                    FontWeight::Bold,
                    TextAlign::Center,
                    Rgba::from_hex(0x0B1014),
                );
            } else if state.focus_running {
                canvas.fill_circle(badge_c, 13.5, p.accent);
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
                let art_r = Rect::new(badge_c.x - 13.5, badge_c.y - 13.5, 27.0, 27.0);
                canvas.draw_bgra_rounded(*art_key, art_r, 13.5, bmp.size, &bmp.bgra);
                canvas.stroke_circle(badge_c, 13.5, 1.1, p.accent.with_alpha(0.7));
            } else {
                canvas.fill_circle(badge_c, 13.5, p.accent);
                let badge_r = Rect::new(badge_c.x - 8.0, badge_c.y - 8.0, 16.0, 16.0);
                canvas.draw_music_icon(badge_r, Rgba::from_hex(0x0B1014));
            }

            // Title + Subtitle
            let (title, subtitle) = if focus_alert {
                (
                    "Focus Complete!".to_string(),
                    "Session finished • Click to dismiss".to_string(),
                )
            } else if state.focus_running {
                let mins = state.focus_remaining_secs / 60;
                let secs = state.focus_remaining_secs % 60;
                (
                    format!("Focus  {:02}:{:02}", mins, secs),
                    "Deep work session active".to_string(),
                )
            } else {
                let artist = if state.media.artist.is_empty() {
                    "Now Playing".to_string()
                } else {
                    truncate(&state.media.artist, 24)
                };
                (truncate(&state.media.title, 22), artist)
            };
            let text_x = pill_rect.x + 42.0;
            let text_w = (pill_rect.w - if focus_alert { 54.0 } else { 78.0 }).max(40.0);
            canvas.draw_text(
                &title,
                Rect::new(text_x, y + 5.0, text_w, 17.0),
                12.0,
                FontWeight::SemiBold,
                TextAlign::Left,
                p.text_primary,
            );
            canvas.draw_text(
                &subtitle,
                Rect::new(text_x, y + 22.0, text_w, 15.0),
                10.5,
                FontWeight::Regular,
                TextAlign::Left,
                p.text_secondary,
            );

            // Quick play/pause button on right (hidden during focus-complete banner)
            if !focus_alert {
                let ctrl_rect = Rect::new(pill_rect.right() - 32.0, y + 8.0, 24.0, h - 16.0);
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
                    canvas.fill_rounded_rect(ctrl_rect, 8.0, p.surface_hover);
                }
                canvas.draw_pause_icon(ctrl_rect.inset(5.0, 6.0), p.text_secondary);
            }
        } else {
            // Interactive Volume Slider Capsule (matches Screenshot 1 center pill!)
            canvas.liquid_pill(pill_rect, r_pill, pill_bg, p.accent, p.is_dark);

            // Speaker mute toggle button
            let mute_rect = Rect::new(pill_rect.x + 10.0, y + 6.0, 28.0, h - 12.0);
            let mute_hov = push_hit(state, mute_rect, UiAction::ToggleMute);
            if mute_hov {
                canvas.fill_rounded_rect(mute_rect, 10.0, p.surface_hover);
            }
            canvas.draw_speaker_icon(
                Rect::new(mute_rect.x + 6.0, y + (h - 15.0) * 0.5, 16.0, 15.0),
                state.audio.muted,
                if state.audio.muted {
                    p.text_muted
                } else {
                    p.text_primary
                },
            );

            // Interactive draggable horizontal volume slider bar
            let track_x = pill_rect.x + 44.0;
            let track_w = (pill_rect.w - 98.0).max(60.0);
            let track_rect = Rect::new(track_x, y + (h - 6.0) * 0.5, track_w, 6.0);
            let slider_hit = Rect::new(track_x, y + 4.0, track_w, h - 8.0);
            state.volume_slider_rects.push(slider_hit);
            let slider_active = state.dragging_volume_rect.is_some() || slider_hit.contains(state.cursor);
            let vol_frac = if state.audio.muted {
                0.0
            } else {
                state.audio.volume_percent as f32 / 100.0
            };
            canvas.progress_bar(
                track_rect,
                vol_frac,
                Rgba::WHITE.with_alpha(0.14),
                p.accent,
            );
            // Circular draggable thumb handle
            let thumb_x = track_rect.x + track_rect.w * vol_frac.clamp(0.0, 1.0);
            let thumb_c = Point::new(thumb_x, track_rect.center().y);
            let thumb_r = if slider_active { 6.5 } else { 5.0 };
            canvas.fill_circle(thumb_c, thumb_r + 1.5, p.accent.with_alpha(0.32));
            canvas.fill_circle(thumb_c, thumb_r, p.text_primary);
            canvas.fill_circle(thumb_c, (thumb_r - 2.2).max(1.5), p.accent);

            // Percentage text on right
            let vol_txt = if state.audio.muted {
                "Mute".to_string()
            } else {
                format!("{}%", state.audio.volume_percent)
            };
            canvas.draw_text(
                &vol_txt,
                Rect::new(pill_rect.right() - 48.0, y, 36.0, h),
                12.5,
                FontWeight::SemiBold,
                TextAlign::Right,
                p.text_primary,
            );
        }

        x += center_w + gap;
    }

    // -------------------------------------------------------------------------
    // PILL 4: Icon-Only App Dock Capsule ( [⊞]  [icons...]  [⚙] )
    // -------------------------------------------------------------------------
    {
        let dock_rect = Rect::new(x, y, dock_w, h);
        state.interactive_regions.push(dock_rect);
        canvas.liquid_pill(dock_rect, r_pill, pill_bg, p.accent, p.is_dark);

        let mut dx = dock_rect.x + 12.0;
        let icon_btn_y = y + 5.0;
        let icon_btn_h = h - 10.0;

        // Start 2x2 Grid Button
        let start_rect = Rect::new(dx, icon_btn_y, 32.0, icon_btn_h);
        let start_hov = push_hit(
            state,
            start_rect,
            UiAction::ToggleOverlay(ActiveOverlay::Start),
        );
        if state.overlay == ActiveOverlay::Start || start_hov {
            canvas.fill_rounded_rect(
                start_rect,
                10.0,
                if state.overlay == ActiveOverlay::Start {
                    p.surface_active
                } else {
                    p.surface_hover
                },
            );
        }
        canvas.draw_grid_icon(
            Rect::new(start_rect.x + 8.0, start_rect.y + 9.0, 16.0, 16.0),
            p.accent,
        );
        dx += 36.0;

        // Running App Icons (icon-only with glowing underline indicator!)
        let windows_snapshot: Vec<(isize, String, bool)> = state
            .windows
            .iter()
            .take(max_dock_apps)
            .map(|w| (w.hwnd, w.title.clone(), w.is_active))
            .collect();
        for (hwnd, title, active) in windows_snapshot {
            let item_rect = Rect::new(dx, icon_btn_y, 34.0, icon_btn_h);
            state.dock_window_rects.push((item_rect, hwnd));
            let hov = push_hit(state, item_rect, UiAction::ActivateWindow(hwnd));
            let lift = state.dock_hover_level(hwnd);
            if hov || lift > 0.05 {
                let hover_alpha = if hov { 1.0 } else { (lift * 0.7).clamp(0.0, 1.0) };
                canvas.fill_rounded_rect(
                    item_rect,
                    10.0,
                    p.surface_hover.with_alpha(p.surface_hover.a * hover_alpha),
                );
            }
            let icon_sz = 22.0 + 5.5 * lift;
            let icon_lift_y = -4.5 * lift;
            let icon_r = Rect::new(
                item_rect.x + (item_rect.w - icon_sz) * 0.5,
                item_rect.y + 4.0 + (22.0 - icon_sz) * 0.5 + icon_lift_y,
                icon_sz,
                icon_sz,
            );
            if let Some(icon) = state.ensure_window_icon(hwnd) {
                canvas.draw_bgra_icon((hwnd as u64) ^ 0x1000_0000, icon_r, icon.size, &icon.bgra);
            } else {
                // Sleek monogram tile fallback if an app doesn't expose an HICON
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
                    11.5 + 1.5 * lift,
                    FontWeight::Bold,
                    TextAlign::Center,
                    p.accent,
                );
            }
            // Underline indicator bar under open/active apps
            if active {
                let ind_w = 14.0 + 3.0 * lift;
                canvas.fill_rounded_rect(
                    Rect::new(item_rect.center().x - ind_w * 0.5, item_rect.bottom() - 3.0, ind_w, 2.5),
                    1.25,
                    p.accent,
                );
            } else {
                let ind_w = 7.0 + 3.0 * lift;
                canvas.fill_rounded_rect(
                    Rect::new(item_rect.center().x - ind_w * 0.5, item_rect.bottom() - 2.8, ind_w, 2.0),
                    1.0,
                    p.text_muted.with_alpha((0.65 + 0.30 * lift).clamp(0.0, 1.0)),
                );
            }
            dx += 38.0;
        }

        // Settings Gear Button on right end of dock
        let set_rect = Rect::new(dock_rect.right() - 44.0, icon_btn_y, 32.0, icon_btn_h);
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
        canvas.draw_gear_icon(
            Rect::new(set_rect.x + 7.0, set_rect.y + 8.0, 18.0, 18.0),
            if state.overlay == ActiveOverlay::Settings {
                p.accent
            } else {
                p.text_secondary
            },
        );

        x += dock_w + gap;
    }

    // -------------------------------------------------------------------------
    // PILL 4b: Clipboard History Button
    // -------------------------------------------------------------------------
    if show_clip {
        let clip_rect = Rect::new(x, y, clip_w, h);
        state.interactive_regions.push(clip_rect);
        let clip_hov = push_hit(
            state,
            clip_rect,
            UiAction::ToggleOverlay(ActiveOverlay::Clipboard),
        );
        let bg = if state.overlay == ActiveOverlay::Clipboard {
            pill_bg.mix(p.accent, 0.24)
        } else if clip_hov {
            pill_bg.mix(p.accent, 0.14)
        } else {
            pill_bg
        };
        canvas.liquid_pill(clip_rect, r_pill, bg, p.accent, p.is_dark);
        let icon_r = Rect::new(
            clip_rect.center().x - 9.0,
            clip_rect.center().y - 9.0,
            18.0,
            18.0,
        );
        canvas.draw_clipboard_icon(
            icon_r,
            if state.overlay == ActiveOverlay::Clipboard {
                p.accent
            } else {
                p.text_secondary
            },
        );
        x += clip_w + gap;
    }

    // -------------------------------------------------------------------------
    // PILL 5: Far-Right Circular Ring Gauge Orb (Window Switcher / RAM Ring)
    // -------------------------------------------------------------------------
    if show_orb {
        let orb_rect = Rect::new(x, y, orb_w, h);
        state.interactive_regions.push(orb_rect);
        let orb_hov = push_hit(
            state,
            orb_rect,
            UiAction::ToggleOverlay(ActiveOverlay::Switcher),
        );
        let bg = if state.overlay == ActiveOverlay::Switcher {
            pill_bg.mix(p.accent, 0.24)
        } else if orb_hov {
            pill_bg.mix(p.accent, 0.14)
        } else {
            pill_bg
        };
        canvas.liquid_pill(orb_rect, r_pill, bg, p.accent, p.is_dark);

        let ring_frac = if state.focus_running {
            let total = (state.config.focus_minutes.max(1) * 60) as f32;
            (state.focus_remaining_secs as f32 / total).clamp(0.05, 1.0)
        } else {
            (state.telemetry.ram_percent / 100.0).clamp(0.08, 1.0)
        };
        canvas.draw_ring_gauge(
            orb_rect.center(),
            10.5,
            ring_frac,
            Rgba::WHITE.with_alpha(0.16),
            p.accent,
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

fn render_home_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 684.0f32.min(width - 28.0);
    let panel = Rect::new((width - w) * 0.5, y, w, h);
    state.active_overlay_rect = Some(panel);
    let panel_bg = if p.is_dark {
        Rgba::from_hex(0x0B0E15)
            .mix(p.accent, 0.07)
            .with_alpha(p.surface_elevated.a.clamp(0.92, 0.97))
    } else {
        p.surface_elevated
            .with_alpha(p.surface_elevated.a.clamp(0.93, 0.98))
    };
    canvas.liquid_pill(panel, 24.0, panel_bg, p.accent, p.is_dark);

    // -------------------------------------------------------------------------
    // Top 4-Tab Bar (Dashboard | Media | Performance | Workspaces)
    // -------------------------------------------------------------------------
    let tab_bar_h = 46.0;
    let tab_w = (w - 32.0) / 4.0;
    let tab_y = panel.y + 8.0;
    for (idx, tab) in DashboardTab::ALL.iter().enumerate() {
        let tr = Rect::new(panel.x + 16.0 + (idx as f32) * tab_w, tab_y, tab_w, tab_bar_h - 6.0);
        let active = state.dashboard_tab == *tab;
        let hov = push_hit(state, tr, UiAction::SelectDashboardTab(*tab));
        if hov && !active {
            canvas.fill_rounded_rect(tr.inset(6.0, 2.0), 10.0, p.surface_hover);
        }
        let fg = if active { p.accent } else { p.text_secondary };
        let icon_r = Rect::new(tr.center().x - 7.5, tr.y + 2.0, 15.0, 15.0);
        match tab {
            DashboardTab::Dashboard => canvas.draw_grid_icon(icon_r, fg),
            DashboardTab::Media => canvas.draw_music_icon(icon_r, fg),
            DashboardTab::Performance => {
                canvas.draw_ring_gauge(icon_r.center(), 6.0, 0.72, fg.with_alpha(0.28), fg)
            }
            DashboardTab::Workspaces => canvas.draw_workspaces_icon(icon_r, fg),
        }
        canvas.draw_text(
            tab.label(),
            Rect::new(tr.x, tr.y + 18.0, tr.w, 16.0),
            11.0,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Center,
            fg,
        );
    }
    // Smooth spring-sliding active tab indicator
    let tab_pos = if state.config.dock_magnification {
        state.dash_tab_spring.value()
    } else {
        state.dashboard_tab.index() as f32
    };
    let line_w = (tab_w * 0.44).min(58.0);
    let ind_cx = panel.x + 16.0 + (tab_pos + 0.5) * tab_w;
    canvas.fill_rounded_rect(
        Rect::new(ind_cx - line_w * 0.5, tab_y + tab_bar_h - 8.5, line_w, 2.5),
        1.25,
        p.accent,
    );

    // Subtle divider under tab bar
    let content_y = panel.y + tab_bar_h + 6.0;
    canvas.draw_line(
        Point::new(panel.x + 18.0, content_y - 4.0),
        Point::new(panel.right() - 18.0, content_y - 4.0),
        1.0,
        p.border,
    );

    let content = Rect::new(
        panel.x + 16.0,
        content_y + 4.0,
        panel.w - 32.0,
        panel.bottom() - content_y - 18.0,
    );

    match state.dashboard_tab {
        DashboardTab::Dashboard => render_dash_overview(canvas, state, content),
        DashboardTab::Media => render_dash_media(canvas, state, content),
        DashboardTab::Performance => render_dash_performance(canvas, state, content),
        DashboardTab::Workspaces => render_dash_workspaces(canvas, state, content),
    }
}

fn render_dash_overview(canvas: &mut Canvas<'_>, state: &mut AppState, area: Rect) {
    let p = state.palette;
    let gap = 10.0;
    let card_bg = if p.is_dark {
        Rgba::WHITE.with_alpha(0.05)
    } else {
        Rgba::BLACK.with_alpha(0.04)
    };

    // Right column: Now Playing + Bongo Cat (spans full height)
    let right_w = 198.0f32.min(area.w * 0.32);
    let left_total_w = area.w - right_w - gap;
    let top_h = 84.0;
    let bot_h = (area.h - top_h - gap).max(120.0);

    // 1. Top-Left Card: Sun / Time-of-day Status
    let greet_w = (left_total_w * 0.38).min(176.0);
    let greet_r = Rect::new(area.x, area.y, greet_w, top_h);
    canvas.fill_rounded_rect(greet_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(greet_r, 16.0, 1.0, p.border);
    canvas.draw_sun_icon(
        Rect::new(greet_r.x + 14.0, greet_r.center().y - 18.0, 36.0, 36.0),
        p.accent,
    );
    let st = unsafe { GetLocalTime() };
    let greeting = match st.wHour {
        5..=11 => "Morning",
        12..=17 => "Afternoon",
        18..=21 => "Evening",
        _ => "Night",
    };
    canvas.draw_text(
        greeting,
        Rect::new(greet_r.x + 56.0, greet_r.y + 18.0, greet_w - 64.0, 22.0),
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    let bat_or_ram = if let Some(b) = state.telemetry.battery_percent {
        format!(
            "Battery {}%{}",
            b,
            if state.telemetry.on_ac_power { " (AC)" } else { "" }
        )
    } else {
        format!("RAM {:.0}% used", state.telemetry.ram_percent)
    };
    canvas.draw_text(
        &bat_or_ram,
        Rect::new(greet_r.x + 56.0, greet_r.y + 42.0, greet_w - 64.0, 18.0),
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_secondary,
    );

    // 2. Top-Middle Card: User / System Profile & Uptime
    let prof_x = greet_r.right() + gap;
    let prof_w = left_total_w - greet_w - gap;
    let prof_r = Rect::new(prof_x, area.y, prof_w, top_h);
    canvas.fill_rounded_rect(prof_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(prof_r, 16.0, 1.0, p.border);

    let av_c = Point::new(prof_r.x + 36.0, prof_r.center().y);
    canvas.fill_circle(av_c, 24.0, p.accent_soft);
    canvas.fill_circle(av_c, 20.0, p.accent);
    canvas.draw_text(
        &state.user_initial,
        Rect::new(av_c.x - 16.0, av_c.y - 16.0, 32.0, 32.0),
        16.0,
        FontWeight::Bold,
        TextAlign::Center,
        Rgba::from_hex(0x0B1014),
    );

    let up_ms = unsafe { GetTickCount64() };
    let up_mins = up_ms / 60_000;
    let up_h = up_mins / 60;
    let up_m = up_mins % 60;
    let info_x = prof_r.x + 70.0;
    let info_w = (prof_r.w - 78.0).max(60.0);
    canvas.draw_text(
        &format!("User : {}", truncate(&state.username, 16)),
        Rect::new(info_x, prof_r.y + 14.0, info_w, 18.0),
        11.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        "OS : Windows 11",
        Rect::new(info_x, prof_r.y + 33.0, info_w, 18.0),
        11.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_secondary,
    );
    canvas.draw_text(
        &format!("Up : {}h {}m", up_h, up_m),
        Rect::new(info_x, prof_r.y + 52.0, info_w, 18.0),
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );

    // 3. Bottom-Left Card: Stacked Vertical Digital Clock ( 12 / ⋮ / 55 )
    let bot_y = greet_r.bottom() + gap;
    let clk_w = 78.0;
    let clk_r = Rect::new(area.x, bot_y, clk_w, bot_h);
    canvas.fill_rounded_rect(clk_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(clk_r, 16.0, 1.0, p.border);
    let hour_str = if state.config.clock_24h {
        format!("{:02}", st.wHour)
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            v => v,
        };
        format!("{:02}", h12)
    };
    let min_str = format!("{:02}", st.wMinute);
    canvas.draw_mono_text(
        &hour_str,
        Rect::new(clk_r.x, clk_r.y + 24.0, clk_w, 38.0),
        28.0,
        FontWeight::Bold,
        TextAlign::Center,
        p.text_primary,
    );
    for d in 0..3 {
        canvas.fill_circle(
            Point::new(clk_r.center().x - 8.0 + (d as f32) * 8.0, clk_r.y + 72.0),
            2.2,
            p.accent,
        );
    }
    canvas.draw_mono_text(
        &min_str,
        Rect::new(clk_r.x, clk_r.y + 82.0, clk_w, 38.0),
        28.0,
        FontWeight::Bold,
        TextAlign::Center,
        p.text_primary,
    );
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let wd = weekdays.get(st.wDayOfWeek as usize).copied().unwrap_or("Mon");
    canvas.draw_text(
        &format!("{}, {}", wd, st.wDay),
        Rect::new(clk_r.x, clk_r.bottom() - 34.0, clk_w, 20.0),
        11.5,
        FontWeight::Medium,
        TextAlign::Center,
        p.text_secondary,
    );

    // 4. Bottom-Middle Card: Real Monthly Calendar Grid
    let res_w = 92.0;
    let cal_x = clk_r.right() + gap;
    let cal_w = (left_total_w - clk_w - res_w - gap * 2.0).max(160.0);
    let cal_r = Rect::new(cal_x, bot_y, cal_w, bot_h);
    canvas.fill_rounded_rect(cal_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(cal_r, 16.0, 1.0, p.border);
    render_month_calendar(canvas, cal_r, st.wYear as i32, st.wMonth as i32, st.wDay as i32, p);

    // 5. Bottom-Right-Inner Card: 3 Vertical Resource Bars (CPU / RAM / Disk)
    let res_x = cal_r.right() + gap;
    let res_r = Rect::new(res_x, bot_y, res_w, bot_h);
    canvas.fill_rounded_rect(res_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(res_r, 16.0, 1.0, p.border);

    let bar_track = Rgba::WHITE.with_alpha(0.10);
    let metrics = [
        ("CPU", state.telemetry.cpu_percent / 100.0, p.accent),
        ("RAM", state.telemetry.ram_percent / 100.0, p.accent.mix(p.success, 0.35)),
        ("DSK", state.telemetry.disk_percent / 100.0, p.accent.mix(p.warning, 0.35)),
    ];
    let col_w = (res_w - 16.0) / 3.0;
    for (i, (lbl, frac, col)) in metrics.iter().enumerate() {
        let bx = res_r.x + 8.0 + (i as f32) * col_w;
        let bar_r = Rect::new(bx + (col_w - 8.0) * 0.5, res_r.y + 18.0, 8.0, res_r.h - 48.0);
        canvas.draw_vertical_bar(bar_r, *frac, bar_track, *col);
        canvas.draw_text(
            lbl,
            Rect::new(bx, res_r.bottom() - 24.0, col_w, 16.0),
            9.5,
            FontWeight::SemiBold,
            TextAlign::Center,
            p.text_muted,
        );
    }

    // 6. Far-Right Column: Now Playing Media Card + Cute Bongo Cat
    let media_r = Rect::new(area.right() - right_w, area.y, right_w, area.h);
    canvas.fill_rounded_rect(media_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(media_r, 16.0, 1.0, p.border);

    // Album / Accent art tile
    let art_s = 74.0;
    let art_r = Rect::new(media_r.center().x - art_s * 0.5, media_r.y + 14.0, art_s, art_s);
    if let Some((art_key, bmp)) = state.media_art.as_ref() {
        canvas.draw_bgra_rounded(*art_key, art_r, 16.0, bmp.size, &bmp.bgra);
        canvas.stroke_rounded_rect(art_r, 16.0, 1.2, p.accent.with_alpha(0.6));
    } else {
        canvas.fill_rounded_rect(art_r, 16.0, p.accent_soft);
        canvas.stroke_rounded_rect(art_r, 16.0, 1.2, p.accent.with_alpha(0.6));
        canvas.draw_music_icon(art_r.inset(20.0, 20.0), p.accent);
    }

    let track = if state.media.title.is_empty() {
        "No media playing"
    } else {
        &state.media.title
    };
    let artist = if state.media.artist.is_empty() {
        "Windows Media"
    } else {
        &state.media.artist
    };
    canvas.draw_text(
        &truncate(track, 20),
        Rect::new(media_r.x + 10.0, art_r.bottom() + 8.0, media_r.w - 20.0, 18.0),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        p.text_primary,
    );
    canvas.draw_text(
        &truncate(artist, 22),
        Rect::new(media_r.x + 10.0, art_r.bottom() + 26.0, media_r.w - 20.0, 16.0),
        10.5,
        FontWeight::Regular,
        TextAlign::Center,
        p.text_muted,
    );

    // Media transport buttons (crisp vector icons)
    let ctrl_y = art_r.bottom() + 48.0;
    let bw = 34.0;
    let start_bx = media_r.center().x - (bw * 3.0 + 12.0) * 0.5;
    let prev_r = Rect::new(start_bx, ctrl_y, bw, 26.0);
    let play_r = Rect::new(start_bx + bw + 6.0, ctrl_y, bw, 26.0);
    let next_r = Rect::new(start_bx + (bw + 6.0) * 2.0, ctrl_y, bw, 26.0);
    if push_hit(state, prev_r, UiAction::Media(MediaCommand::Previous)) {
        canvas.fill_rounded_rect(prev_r, 9.0, p.surface_hover);
    } else {
        canvas.fill_rounded_rect(prev_r, 9.0, p.surface_bg);
    }
    canvas.draw_prev_icon(prev_r, p.text_primary);

    let play_hov = push_hit(state, play_r, UiAction::Media(MediaCommand::TogglePlayPause));
    canvas.fill_rounded_rect(play_r, 9.0, if play_hov { p.accent } else { p.accent_soft });
    let play_fg = if play_hov { Rgba::from_hex(0x0B1014) } else { p.accent };
    if state.media.is_playing {
        canvas.draw_pause_icon(play_r, play_fg);
    } else {
        canvas.draw_play_icon(play_r, play_fg);
    }

    if push_hit(state, next_r, UiAction::Media(MediaCommand::Next)) {
        canvas.fill_rounded_rect(next_r, 9.0, p.surface_hover);
    } else {
        canvas.fill_rounded_rect(next_r, 9.0, p.surface_bg);
    }
    canvas.draw_next_icon(next_r, p.text_primary);

    // Cute Bongo Cat peeking at the bottom of the media card!
    let cat_r = Rect::new(media_r.x + 18.0, media_r.bottom() - 82.0, media_r.w - 36.0, 74.0);
    canvas.draw_bongo_cat(
        cat_r,
        state.visualizer_phase,
        state.media.is_playing,
        if p.is_dark { Rgba::from_hex(0x181C24) } else { Rgba::from_hex(0x2B2528) },
        p.accent,
    );
}

fn render_dash_media(canvas: &mut Canvas<'_>, state: &mut AppState, area: Rect) {
    let p = state.palette;
    let card_bg = if p.is_dark {
        Rgba::WHITE.with_alpha(0.05)
    } else {
        Rgba::BLACK.with_alpha(0.04)
    };
    canvas.fill_rounded_rect(area, 18.0, card_bg);
    canvas.stroke_rounded_rect(area, 18.0, 1.0, p.border);

    // Left: Circular Radial Audio Visualizer + Album Art Disc
    let vis_center = Point::new(area.x + 116.0, area.center().y);
    canvas.draw_radial_visualizer(
        vis_center,
        48.0,
        24.0,
        state.visualizer_phase,
        state.media.is_playing,
        p.accent,
    );
    if let Some((art_key, bmp)) = state.media_art.as_ref() {
        let art_r = Rect::new(vis_center.x - 44.0, vis_center.y - 44.0, 88.0, 88.0);
        canvas.draw_bgra_rounded(*art_key, art_r, 44.0, bmp.size, &bmp.bgra);
        canvas.stroke_circle(vis_center, 44.0, 2.0, p.accent.with_alpha(0.75));
    } else {
        canvas.fill_circle(vis_center, 46.0, p.accent_soft);
        canvas.fill_circle(vis_center, 36.0, p.surface_bg);
        canvas.draw_music_icon(
            Rect::new(vis_center.x - 16.0, vis_center.y - 16.0, 32.0, 32.0),
            p.accent,
        );
    }

    // Center: Track info + large circular controls + source badge
    let mid_x = area.x + 226.0;
    let mid_w = (area.w - 410.0).max(170.0);
    let track = if state.media.title.is_empty() {
        "Nothing Playing"
    } else {
        &state.media.title
    };
    let artist = if !state.media.artist.is_empty() {
        &state.media.artist
    } else if state.media.has_session && !state.media.title.is_empty() {
        if state.media.is_playing {
            "Now Playing • Active Media Session"
        } else {
            "Paused • Active Media Session"
        }
    } else {
        "Start music in Spotify, YouTube, or any app"
    };
    canvas.draw_text(
        &truncate(track, 28),
        Rect::new(mid_x, area.y + 42.0, mid_w, 26.0),
        16.0,
        FontWeight::Bold,
        TextAlign::Center,
        p.text_primary,
    );
    canvas.draw_text(
        &truncate(artist, 34),
        Rect::new(mid_x, area.y + 70.0, mid_w, 20.0),
        12.0,
        FontWeight::Regular,
        TextAlign::Center,
        p.text_secondary,
    );

    // Large transport buttons (crisp vector Prev | Play/Pause Circle | Next)
    let ctrl_y = area.y + 110.0;
    let mid_cx = mid_x + mid_w * 0.5;
    let prev_r = Rect::new(mid_cx - 72.0, ctrl_y + 4.0, 36.0, 32.0);
    if push_hit(state, prev_r, UiAction::Media(MediaCommand::Previous)) {
        canvas.fill_rounded_rect(prev_r, 10.0, p.surface_hover);
    } else {
        canvas.fill_rounded_rect(prev_r, 10.0, p.surface_bg);
    }
    canvas.draw_prev_icon(prev_r, p.text_primary);

    let play_r = Rect::new(mid_cx - 22.0, ctrl_y - 2.0, 44.0, 44.0);
    let play_hov = push_hit(state, play_r, UiAction::Media(MediaCommand::TogglePlayPause));
    canvas.fill_circle(
        play_r.center(),
        21.0,
        if play_hov {
            p.accent.mix(Rgba::WHITE, 0.14)
        } else {
            p.accent
        },
    );
    if state.media.is_playing {
        canvas.draw_pause_icon(play_r.inset(8.0, 8.0), Rgba::from_hex(0x0B1014));
    } else {
        canvas.draw_play_icon(play_r.inset(8.0, 8.0), Rgba::from_hex(0x0B1014));
    }

    let next_r = Rect::new(mid_cx + 36.0, ctrl_y + 4.0, 36.0, 32.0);
    if push_hit(state, next_r, UiAction::Media(MediaCommand::Next)) {
        canvas.fill_rounded_rect(next_r, 10.0, p.surface_hover);
    } else {
        canvas.fill_rounded_rect(next_r, 10.0, p.surface_bg);
    }
    canvas.draw_next_icon(next_r, p.text_primary);

    // Real playback progress bar with click-to-seek and current/total timestamps
    let prog_r = Rect::new(mid_x + 14.0, ctrl_y + 56.0, mid_w - 28.0, 6.0);
    let dur_ms = state.media.duration_ms;
    let pos_ms = if dur_ms > 0 {
        (state.media_pos_ms.round() as u64).min(dur_ms)
    } else {
        0
    };
    let progress_frac = if dur_ms > 0 {
        (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let seek_hit = Rect::new(prog_r.x, prog_r.y - 8.0, prog_r.w, prog_r.h + 16.0);
    if dur_ms > 0 {
        state.media_seek_rect = Some(seek_hit);
    }
    let seek_hov = dur_ms > 0 && seek_hit.contains(state.cursor);
    canvas.progress_bar(prog_r, progress_frac, Rgba::WHITE.with_alpha(0.16), p.accent);
    if dur_ms > 0 {
        let thumb_x = prog_r.x + prog_r.w * progress_frac;
        let thumb_c = Point::new(thumb_x, prog_r.center().y);
        let thumb_r = if seek_hov { 6.0 } else { 4.2 };
        canvas.fill_circle(thumb_c, thumb_r + 1.4, p.accent.with_alpha(0.32));
        canvas.fill_circle(thumb_c, thumb_r, p.text_primary);
    }

    let time_y = prog_r.bottom() + 4.0;
    let cur_str = if dur_ms > 0 {
        format_mm_ss(pos_ms)
    } else {
        "--:--".to_string()
    };
    let tot_str = if dur_ms > 0 {
        format_mm_ss(dur_ms)
    } else {
        "--:--".to_string()
    };
    canvas.draw_mono_text(
        &cur_str,
        Rect::new(prog_r.x, time_y, 56.0, 14.0),
        10.0,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_secondary,
    );
    canvas.draw_mono_text(
        &tot_str,
        Rect::new(prog_r.right() - 56.0, time_y, 56.0, 14.0),
        10.0,
        FontWeight::Medium,
        TextAlign::Right,
        p.text_secondary,
    );

    // Source badge pill
    let badge_w = 136.0;
    let badge_r = Rect::new(mid_cx - badge_w * 0.5, time_y + 18.0, badge_w, 24.0);
    canvas.fill_rounded_rect(badge_r, 13.0, p.accent_soft);
    canvas.draw_text(
        if state.media.is_playing {
            "●  Now Playing"
        } else {
            "●  Windows Media"
        },
        badge_r,
        11.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        p.accent,
    );

    // Right: Large Animated Bongo Cat Mascot!
    let cat_r = Rect::new(area.right() - 178.0, area.center().y - 54.0, 158.0, 108.0);
    canvas.draw_bongo_cat(
        cat_r,
        state.visualizer_phase,
        state.media.is_playing,
        if p.is_dark { Rgba::from_hex(0x181C24) } else { Rgba::from_hex(0x2B2528) },
        p.accent,
    );
}

fn render_dash_performance(canvas: &mut Canvas<'_>, state: &mut AppState, area: Rect) {
    let p = state.palette;
    let gap = 10.0;
    let card_bg = if p.is_dark {
        Rgba::WHITE.with_alpha(0.05)
    } else {
        Rgba::BLACK.with_alpha(0.04)
    };

    // Top-left: Live CPU Sparkline Card
    let left_w = (area.w - gap) * 0.58;
    let right_w = area.w - left_w - gap;
    let cpu_card = Rect::new(area.x, area.y, left_w, 132.0);
    canvas.fill_rounded_rect(cpu_card, 16.0, card_bg);
    canvas.stroke_rounded_rect(cpu_card, 16.0, 1.0, p.border);
    canvas.draw_text(
        &format!("CPU Utilization   {:.0}%", state.telemetry.cpu_percent),
        Rect::new(cpu_card.x + 14.0, cpu_card.y + 10.0, cpu_card.w - 28.0, 20.0),
        12.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_sparkline(
        Rect::new(cpu_card.x + 14.0, cpu_card.y + 38.0, cpu_card.w - 28.0, 78.0),
        &state.cpu_history,
        p.accent,
    );

    // Top-right: Focus Timer Card
    let timer_card = Rect::new(cpu_card.right() + gap, area.y, right_w, 132.0);
    let focus_alert = state.is_focus_alert_active();
    canvas.fill_rounded_rect(
        timer_card,
        16.0,
        if focus_alert {
            p.success.with_alpha(0.16)
        } else {
            card_bg
        },
    );
    canvas.stroke_rounded_rect(
        timer_card,
        16.0,
        1.0,
        if focus_alert { p.success } else { p.border },
    );
    canvas.draw_text(
        if focus_alert {
            "Focus Complete!"
        } else {
            "Focus Timer"
        },
        Rect::new(timer_card.x + 14.0, timer_card.y + 10.0, timer_card.w - 28.0, 18.0),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        if focus_alert { p.success } else { p.text_secondary },
    );
    let mins = state.focus_remaining_secs / 60;
    let secs = state.focus_remaining_secs % 60;
    canvas.draw_mono_text(
        &format!("{:02}:{:02}", mins, secs),
        Rect::new(timer_card.x + 14.0, timer_card.y + 36.0, timer_card.w - 28.0, 38.0),
        28.0,
        FontWeight::Bold,
        TextAlign::Left,
        if focus_alert { p.success } else { p.text_primary },
    );
    let bw = (timer_card.w - 36.0) * 0.5;
    if focus_alert {
        draw_button(
            canvas,
            state,
            Rect::new(timer_card.x + 14.0, timer_card.bottom() - 40.0, timer_card.w - 28.0, 28.0),
            "Dismiss Alert",
            UiAction::DismissFocusAlert,
            true,
        );
    } else {
        draw_button(
            canvas,
            state,
            Rect::new(timer_card.x + 14.0, timer_card.bottom() - 40.0, bw, 28.0),
            if state.focus_running { "Pause" } else { "Start" },
            UiAction::ToggleFocusTimer,
            true,
        );
        draw_button(
            canvas,
            state,
            Rect::new(timer_card.x + 22.0 + bw, timer_card.bottom() - 40.0, bw, 28.0),
            "Reset",
            UiAction::ResetFocusTimer,
            false,
        );
    }

    // Bottom row: RAM, Disk, Network cards + To-Do preview
    let bot_y = cpu_card.bottom() + gap;
    let bot_h = (area.bottom() - bot_y).max(100.0);
    let stat_w = (left_w - gap) * 0.5;

    let ram_r = Rect::new(area.x, bot_y, stat_w, bot_h);
    canvas.fill_rounded_rect(ram_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(ram_r, 16.0, 1.0, p.border);
    canvas.draw_text(
        "Memory",
        Rect::new(ram_r.x + 14.0, ram_r.y + 12.0, stat_w - 28.0, 18.0),
        11.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_muted,
    );
    canvas.draw_text(
        &format!("{:.1} / {:.0} GB", state.telemetry.ram_used_gb, state.telemetry.ram_total_gb),
        Rect::new(ram_r.x + 14.0, ram_r.y + 36.0, stat_w - 28.0, 22.0),
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.progress_bar(
        Rect::new(ram_r.x + 14.0, ram_r.bottom() - 28.0, stat_w - 28.0, 8.0),
        state.telemetry.ram_percent / 100.0,
        Rgba::WHITE.with_alpha(0.12),
        p.accent,
    );

    let dsk_r = Rect::new(ram_r.right() + gap, bot_y, stat_w, bot_h);
    canvas.fill_rounded_rect(dsk_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(dsk_r, 16.0, 1.0, p.border);
    canvas.draw_text(
        "Storage & Net",
        Rect::new(dsk_r.x + 14.0, dsk_r.y + 12.0, stat_w - 28.0, 18.0),
        11.5,
        FontWeight::Medium,
        TextAlign::Left,
        p.text_muted,
    );
    canvas.draw_text(
        &format!("{:.0} GB free", state.telemetry.disk_free_gb),
        Rect::new(dsk_r.x + 14.0, dsk_r.y + 34.0, stat_w - 28.0, 22.0),
        14.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_mono_text(
        &format!(
            "↓{:.0}K  ↑{:.0}K",
            state.telemetry.net_down_kbps, state.telemetry.net_up_kbps
        ),
        Rect::new(dsk_r.x + 14.0, dsk_r.bottom() - 28.0, stat_w - 28.0, 18.0),
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_secondary,
    );

    // Bottom-right: Quick To-Do List (with inline Add & Delete)
    let todo_r = Rect::new(timer_card.x, bot_y, right_w, bot_h);
    canvas.fill_rounded_rect(todo_r, 16.0, card_bg);
    canvas.stroke_rounded_rect(todo_r, 16.0, 1.0, p.border);
    canvas.draw_text(
        "Quick Tasks",
        Rect::new(todo_r.x + 14.0, todo_r.y + 8.0, right_w - 78.0, 20.0),
        11.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_secondary,
    );
    let add_btn = Rect::new(todo_r.right() - 56.0, todo_r.y + 7.0, 44.0, 20.0);
    let add_hov = push_hit(state, add_btn, UiAction::FocusTodoInput);
    canvas.fill_rounded_rect(
        add_btn,
        6.0,
        if state.todo_input_active || add_hov {
            p.accent_soft
        } else {
            p.surface_bg
        },
    );
    canvas.draw_text(
        "+ Add",
        add_btn,
        10.5,
        FontWeight::SemiBold,
        TextAlign::Center,
        p.accent,
    );

    let mut list_y = todo_r.y + 32.0;
    let max_visible = if state.todo_input_active {
        let input_r = Rect::new(todo_r.x + 10.0, list_y, todo_r.w - 46.0, 24.0);
        canvas.fill_rounded_rect(input_r, 7.0, p.surface_bg);
        canvas.stroke_rounded_rect(input_r, 7.0, 1.0, p.accent.with_alpha(0.75));
        let input_txt = if state.todo_input.is_empty() {
            "New task (Enter)...".to_string()
        } else {
            format!("{}|", truncate(&state.todo_input, 22))
        };
        canvas.draw_text(
            &input_txt,
            input_r.inset(7.0, 0.0),
            11.0,
            FontWeight::Regular,
            TextAlign::Left,
            if state.todo_input.is_empty() {
                p.text_muted
            } else {
                p.text_primary
            },
        );
        let ok_btn = Rect::new(input_r.right() + 4.0, list_y, 22.0, 24.0);
        let ok_hov = push_hit(state, ok_btn, UiAction::AddTodo);
        canvas.fill_rounded_rect(ok_btn, 7.0, if ok_hov { p.accent } else { p.accent_soft });
        canvas.draw_text(
            "✓",
            ok_btn,
            11.5,
            FontWeight::Bold,
            TextAlign::Center,
            if ok_hov {
                Rgba::from_hex(0x0B1014)
            } else {
                p.accent
            },
        );
        list_y += 28.0;
        2
    } else {
        3
    };

    let todos: Vec<(usize, String, bool)> = state
        .config
        .todos
        .iter()
        .enumerate()
        .take(max_visible)
        .map(|(i, t)| (i, t.text.clone(), t.done))
        .collect();
    if todos.is_empty() && !state.todo_input_active {
        canvas.draw_text(
            "No tasks yet • Click + Add",
            Rect::new(todo_r.x + 12.0, list_y + 18.0, todo_r.w - 24.0, 20.0),
            11.0,
            FontWeight::Regular,
            TextAlign::Center,
            p.text_muted,
        );
    } else {
        for (slot_idx, (idx, text, done)) in todos.into_iter().enumerate() {
            let row_y = list_y + (slot_idx as f32) * 26.0;
            let del_r = Rect::new(todo_r.right() - 28.0, row_y + 2.0, 20.0, 20.0);
            let toggle_r = Rect::new(todo_r.x + 10.0, row_y, todo_r.w - 40.0, 24.0);
            if push_hit(state, toggle_r, UiAction::ToggleTodo(idx)) {
                canvas.fill_rounded_rect(toggle_r, 8.0, p.surface_hover);
            }
            let cb_r = Rect::new(toggle_r.x + 5.0, toggle_r.center().y - 6.5, 13.0, 13.0);
            canvas.draw_checkbox(cb_r, done, p.text_muted, p.accent);
            canvas.draw_text(
                &truncate(&text, 24),
                Rect::new(toggle_r.x + 23.0, toggle_r.y, toggle_r.w - 26.0, toggle_r.h),
                11.5,
                FontWeight::Regular,
                TextAlign::Left,
                if done { p.text_muted } else { p.text_primary },
            );
            let del_hov = push_hit(state, del_r, UiAction::DeleteTodo(idx));
            if del_hov {
                canvas.fill_rounded_rect(del_r, 6.0, p.danger.with_alpha(0.22));
            }
            canvas.draw_text(
                "×",
                del_r,
                13.0,
                FontWeight::SemiBold,
                TextAlign::Center,
                if del_hov { p.danger } else { p.text_muted },
            );
        }
    }
}

fn render_dash_workspaces(canvas: &mut Canvas<'_>, state: &mut AppState, area: Rect) {
    let p = state.palette;
    let gap = 10.0;
    let card_bg = if p.is_dark {
        Rgba::WHITE.with_alpha(0.05)
    } else {
        Rgba::BLACK.with_alpha(0.04)
    };

    canvas.draw_text(
        &format!("Active Windows  ({})", state.windows.len()),
        Rect::new(area.x + 4.0, area.y, 240.0, 20.0),
        12.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_secondary,
    );

    let cols = 2usize;
    let cell_w = (area.w - gap) / cols as f32;
    let cell_h = 54.0;
    let list_y = area.y + 28.0;
    let snapshot: Vec<(isize, String, bool)> = state
        .windows
        .iter()
        .take(8)
        .map(|w| (w.hwnd, w.title.clone(), w.is_active))
        .collect();

    if snapshot.is_empty() {
        canvas.draw_text(
            "No open windows right now",
            area,
            13.0,
            FontWeight::Regular,
            TextAlign::Center,
            p.text_muted,
        );
        return;
    }

    for (idx, (hwnd, title, active)) in snapshot.into_iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let r = Rect::new(
            area.x + (col as f32) * (cell_w + gap),
            list_y + (row as f32) * (cell_h + 8.0),
            cell_w,
            cell_h,
        );
        if r.bottom() > area.bottom() + 2.0 {
            break;
        }
        let hov = push_hit(state, r, UiAction::ActivateWindow(hwnd));
        let bg = if active {
            p.surface_active
        } else if hov {
            p.surface_hover
        } else {
            card_bg
        };
        canvas.fill_rounded_rect(r, 14.0, bg);
        canvas.stroke_rounded_rect(
            r,
            14.0,
            1.0,
            if active { p.accent } else { p.border },
        );

        let icon_r = Rect::new(r.x + 12.0, r.center().y - 12.0, 24.0, 24.0);
        if let Some(icon) = state.ensure_window_icon(hwnd) {
            canvas.draw_bgra_icon((hwnd as u64) ^ 0x1000_0000, icon_r, icon.size, &icon.bgra);
        } else {
            canvas.fill_rounded_rect(icon_r, 6.0, p.accent_soft);
        }
        canvas.draw_text(
            &truncate(&title, 30),
            Rect::new(r.x + 44.0, r.y + 10.0, r.w - 56.0, 20.0),
            12.5,
            if active {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Left,
            p.text_primary,
        );
        canvas.draw_text(
            if active { "Focused" } else { "Click to switch" },
            Rect::new(r.x + 44.0, r.y + 29.0, r.w - 56.0, 16.0),
            10.5,
            FontWeight::Regular,
            TextAlign::Left,
            if active { p.accent } else { p.text_muted },
        );
    }
}

fn render_month_calendar(
    canvas: &mut Canvas<'_>,
    rect: Rect,
    year: i32,
    month: i32,
    today: i32,
    p: hyperui_theme::ThemePalette,
) {
    let headers = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let pad_x = 10.0;
    let col_w = (rect.w - pad_x * 2.0) / 7.0;
    let hdr_y = rect.y + 12.0;
    for (i, &h_lbl) in headers.iter().enumerate() {
        canvas.draw_text(
            h_lbl,
            Rect::new(rect.x + pad_x + (i as f32) * col_w, hdr_y, col_w, 16.0),
            10.0,
            FontWeight::SemiBold,
            TextAlign::Center,
            p.text_secondary,
        );
    }

    let first_dow = first_weekday_monday_zero(year, month);
    let days_this = days_in_month(year, month);
    let (py, pm) = if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    };
    let days_prev = days_in_month(py, pm);

    let grid_y = hdr_y + 22.0;
    let row_h = ((rect.bottom() - grid_y - 8.0) / 6.0).clamp(18.0, 24.0);

    for slot in 0..42 {
        let row = slot / 7;
        let col = slot % 7;
        let cell = Rect::new(
            rect.x + pad_x + (col as f32) * col_w,
            grid_y + (row as f32) * row_h,
            col_w,
            row_h,
        );
        let day_offset = slot - first_dow as i32 + 1;
        let (day_num, in_month) = if day_offset < 1 {
            (days_prev + day_offset, false)
        } else if day_offset > days_this {
            (day_offset - days_this, false)
        } else {
            (day_offset, true)
        };
        let is_today = in_month && day_num == today;
        if is_today {
            canvas.fill_circle(cell.center(), (row_h * 0.48).min(11.0), p.accent);
        }
        canvas.draw_text(
            &day_num.to_string(),
            cell,
            10.5,
            if is_today {
                FontWeight::Bold
            } else {
                FontWeight::Regular
            },
            TextAlign::Center,
            if is_today {
                Rgba::from_hex(0x0B1014)
            } else if in_month {
                p.text_primary
            } else {
                p.text_muted.with_alpha(0.55)
            },
        );
    }
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => 30,
    }
}

/// Sakamoto's algorithm returning 0 = Monday .. 6 = Sunday for the 1st of `(year, month)`.
fn first_weekday_monday_zero(year: i32, month: i32) -> usize {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let m = (month.clamp(1, 12) - 1) as usize;
    let sun0 = (y + y / 4 - y / 100 + y / 400 + T[m] + 1).rem_euclid(7);
    ((sun0 + 6) % 7) as usize
}

fn render_start_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 480.0f32.min(width - 24.0);
    let panel = Rect::new(BAR_MARGIN, y, w, h);
    state.active_overlay_rect = Some(panel);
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
            let mut text_rect = row.inset(12.0, 0.0);
            if let Some(icon) = state.ensure_app_icon(app_idx) {
                let icon_r = Rect::new(row.x + 10.0, row.y + (row.h - 18.0) * 0.5, 18.0, 18.0);
                canvas.draw_bgra_icon(
                    (app_idx as u64) ^ 0x2000_0000,
                    icon_r,
                    icon.size,
                    &icon.bgra,
                );
                text_rect = Rect::new(row.x + 36.0, row.y, row.w - 44.0, row.h);
            }
            canvas.draw_text(
                &truncate(&name, 44),
                text_rect,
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
    state.active_overlay_rect = Some(panel);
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

#[derive(Clone, Copy)]
enum QuickTileIcon {
    Wifi,
    Bluetooth,
    Airplane,
    NightLight,
    Theme,
    Focus,
}

#[allow(clippy::too_many_arguments)]
fn draw_quick_tile(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    rect: Rect,
    icon: QuickTileIcon,
    title: &str,
    subtitle: &str,
    active: bool,
    action: UiAction,
) {
    let p = state.palette;
    let hov = push_hit(state, rect, action);
    let bg = if active {
        if hov {
            p.accent.mix(Rgba::WHITE, 0.12)
        } else {
            p.accent
        }
    } else if hov {
        p.surface_hover
    } else {
        p.surface_bg
    };
    canvas.fill_rounded_rect(rect, 13.0, bg);
    canvas.stroke_rounded_rect(
        rect,
        13.0,
        1.0,
        if active {
            p.accent.mix(Rgba::WHITE, 0.25)
        } else {
            p.border
        },
    );

    let fg_primary = if active {
        Rgba::from_hex(0x0B1014)
    } else {
        p.text_primary
    };
    let fg_sub = if active {
        Rgba::from_hex(0x0B1014).with_alpha(0.75)
    } else {
        p.text_muted
    };

    let icon_r = Rect::new(rect.x + 11.0, rect.y + 9.0, 16.0, 16.0);
    match icon {
        QuickTileIcon::Wifi => canvas.draw_wifi_icon(icon_r, fg_primary),
        QuickTileIcon::Bluetooth => canvas.draw_bluetooth_icon(icon_r, fg_primary),
        QuickTileIcon::Airplane => canvas.draw_airplane_icon(icon_r, fg_primary),
        QuickTileIcon::NightLight => canvas.draw_brightness_icon(icon_r, fg_primary),
        QuickTileIcon::Theme => canvas.draw_sun_icon(icon_r, fg_primary),
        QuickTileIcon::Focus => canvas.draw_ring_gauge(
            icon_r.center(),
            6.2,
            if active { 0.78 } else { 0.45 },
            fg_primary.with_alpha(0.28),
            fg_primary,
        ),
    }

    canvas.draw_text(
        title,
        Rect::new(rect.x + 10.0, rect.y + 27.0, rect.w - 20.0, 15.0),
        11.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        fg_primary,
    );
    canvas.draw_text(
        subtitle,
        Rect::new(rect.x + 10.0, rect.y + 41.0, rect.w - 20.0, 13.0),
        9.5,
        FontWeight::Medium,
        TextAlign::Left,
        fg_sub,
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
    let w = 368.0f32.min(width - 24.0);
    let panel = Rect::new(width - BAR_MARGIN - w, y, w, h);
    state.active_overlay_rect = Some(panel);
    state.volume_scroll_rects.push(panel);
    canvas.glass_island(
        panel,
        20.0,
        p.surface_elevated,
        p.border,
        p.border_highlight,
    );

    // Header + Battery pill
    canvas.draw_text(
        "Quick Settings",
        Rect::new(panel.x + 18.0, panel.y + 13.0, 160.0, 22.0),
        14.5,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    let bat_txt = match state.telemetry.battery_percent {
        Some(pct) if state.telemetry.on_ac_power => format!("{}% • Charging", pct),
        Some(pct) => format!("Battery {}%", pct),
        None => "AC Power".to_string(),
    };
    let bat_pill = Rect::new(panel.right() - 126.0, panel.y + 13.0, 108.0, 22.0);
    canvas.fill_rounded_rect(bat_pill, 11.0, p.surface_bg);
    canvas.draw_text(
        &bat_txt,
        bat_pill,
        10.5,
        FontWeight::Medium,
        TextAlign::Center,
        p.text_secondary,
    );

    // 3x2 Quick Action Tiles Grid (Wi-Fi, Bluetooth, Airplane / Night Light, Theme, Focus)
    let grid_x = panel.x + 16.0;
    let grid_y = panel.y + 44.0;
    let gap = 8.0;
    let tile_w = (w - 32.0 - gap * 2.0) / 3.0;
    let tile_h = 58.0;

    let wifi_on = state.radios.wifi_on;
    let wifi_sub = if !state.radios.wifi_available {
        "Settings"
    } else if wifi_on {
        "On"
    } else {
        "Off"
    };
    draw_quick_tile(
        canvas,
        state,
        Rect::new(grid_x, grid_y, tile_w, tile_h),
        QuickTileIcon::Wifi,
        "Wi-Fi",
        wifi_sub,
        wifi_on,
        UiAction::ToggleWifi,
    );

    let bt_on = state.radios.bluetooth_on;
    let bt_sub = if !state.radios.bluetooth_available {
        "Settings"
    } else if bt_on {
        "On"
    } else {
        "Off"
    };
    draw_quick_tile(
        canvas,
        state,
        Rect::new(grid_x + tile_w + gap, grid_y, tile_w, tile_h),
        QuickTileIcon::Bluetooth,
        "Bluetooth",
        bt_sub,
        bt_on,
        UiAction::ToggleBluetooth,
    );

    draw_quick_tile(
        canvas,
        state,
        Rect::new(grid_x + (tile_w + gap) * 2.0, grid_y, tile_w, tile_h),
        QuickTileIcon::Airplane,
        "Airplane",
        "Network",
        false,
        UiAction::OpenSystemUri("ms-settings:network-airplanemode"),
    );

    let row2_y = grid_y + tile_h + gap;
    draw_quick_tile(
        canvas,
        state,
        Rect::new(grid_x, row2_y, tile_w, tile_h),
        QuickTileIcon::NightLight,
        "Night Light",
        "Display",
        false,
        UiAction::OpenSystemUri("ms-settings:nightlight"),
    );

    let theme_sub = match state.config.theme {
        ThemeMode::Auto => "Auto",
        ThemeMode::Dark => "Dark",
        ThemeMode::Light => "Light",
    };
    draw_quick_tile(
        canvas,
        state,
        Rect::new(grid_x + tile_w + gap, row2_y, tile_w, tile_h),
        QuickTileIcon::Theme,
        "Theme",
        theme_sub,
        state.palette.is_dark,
        UiAction::CycleTheme,
    );

    let focus_sub = if state.focus_running {
        "Running"
    } else {
        "Start"
    };
    draw_quick_tile(
        canvas,
        state,
        Rect::new(grid_x + (tile_w + gap) * 2.0, row2_y, tile_w, tile_h),
        QuickTileIcon::Focus,
        "Focus",
        focus_sub,
        state.focus_running,
        UiAction::ToggleFocusTimer,
    );

    // Sliders Card (Volume + Brightness)
    let card_y = row2_y + tile_h + 10.0;
    let card_r = Rect::new(grid_x, card_y, w - 32.0, 94.0);
    canvas.fill_rounded_rect(card_r, 14.0, p.surface_bg);
    canvas.stroke_rounded_rect(card_r, 14.0, 1.0, p.border);

    // Volume Row
    let vol_y = card_r.y + 12.0;
    let mute_r = Rect::new(card_r.x + 10.0, vol_y, 28.0, 28.0);
    let mute_hov = push_hit(state, mute_r, UiAction::ToggleMute);
    if mute_hov {
        canvas.fill_rounded_rect(mute_r, 8.0, p.surface_hover);
    }
    canvas.draw_speaker_icon(
        Rect::new(mute_r.x + 6.0, mute_r.y + 6.5, 16.0, 15.0),
        state.audio.muted,
        if state.audio.muted { p.text_muted } else { p.text_primary },
    );

    let slider_x = card_r.x + 44.0;
    let slider_w = (card_r.w - 98.0).max(80.0);
    let vol_track = Rect::new(slider_x, vol_y + 11.0, slider_w, 6.0);
    let vol_hit = Rect::new(vol_track.x, vol_track.y - 8.0, vol_track.w, vol_track.h + 16.0);
    state.volume_slider_rects.push(vol_hit);
    let vol_frac = if state.audio.muted {
        0.0
    } else {
        state.audio.volume_percent as f32 / 100.0
    };
    canvas.progress_bar(vol_track, vol_frac, Rgba::WHITE.with_alpha(0.14), p.accent);
    let vol_active = state.dragging_volume_rect.is_some() || vol_hit.contains(state.cursor);
    let vol_thumb = Point::new(vol_track.x + vol_track.w * vol_frac.clamp(0.0, 1.0), vol_track.center().y);
    let vol_r = if vol_active { 6.5 } else { 5.2 };
    canvas.fill_circle(vol_thumb, vol_r + 1.5, p.accent.with_alpha(0.32));
    canvas.fill_circle(vol_thumb, vol_r, p.text_primary);
    canvas.fill_circle(vol_thumb, (vol_r - 2.2).max(1.5), p.accent);

    let vol_lbl = if state.audio.muted {
        "Mute".to_string()
    } else {
        format!("{}%", state.audio.volume_percent)
    };
    canvas.draw_mono_text(
        &vol_lbl,
        Rect::new(card_r.right() - 48.0, vol_y, 38.0, 28.0),
        11.0,
        FontWeight::SemiBold,
        TextAlign::Right,
        p.text_secondary,
    );

    // Brightness Row
    let bri_y = card_r.y + 54.0;
    let bri_icon_r = Rect::new(card_r.x + 10.0, bri_y, 28.0, 28.0);
    if push_hit(state, bri_icon_r, UiAction::OpenSystemUri("ms-settings:display")) {
        canvas.fill_rounded_rect(bri_icon_r, 8.0, p.surface_hover);
    }
    canvas.draw_brightness_icon(
        Rect::new(bri_icon_r.x + 6.0, bri_icon_r.y + 6.0, 16.0, 16.0),
        p.text_primary,
    );

    let bri_pct = state.brightness_percent.unwrap_or(80);
    let bri_track = Rect::new(slider_x, bri_y + 11.0, slider_w, 6.0);
    let bri_hit = Rect::new(bri_track.x, bri_track.y - 8.0, bri_track.w, bri_track.h + 16.0);
    state.brightness_slider_rect = Some(bri_hit);
    let bri_frac = (bri_pct as f32 / 100.0).clamp(0.0, 1.0);
    canvas.progress_bar(bri_track, bri_frac, Rgba::WHITE.with_alpha(0.14), p.accent);
    let bri_active = state.dragging_brightness_rect.is_some() || bri_hit.contains(state.cursor);
    let bri_thumb = Point::new(bri_track.x + bri_track.w * bri_frac, bri_track.center().y);
    let bri_r = if bri_active { 6.5 } else { 5.2 };
    canvas.fill_circle(bri_thumb, bri_r + 1.5, p.accent.with_alpha(0.32));
    canvas.fill_circle(bri_thumb, bri_r, p.text_primary);
    canvas.fill_circle(bri_thumb, (bri_r - 2.2).max(1.5), p.accent);

    canvas.draw_mono_text(
        &format!("{}%", bri_pct),
        Rect::new(card_r.right() - 48.0, bri_y, 38.0, 28.0),
        11.0,
        FontWeight::SemiBold,
        TextAlign::Right,
        p.text_secondary,
    );

    // Style & HyperUI Settings quick row
    let mid_y = card_r.bottom() + 10.0;
    let half_w = (w - 32.0 - gap) * 0.5;
    let surf_lbl = match state.config.surface {
        SurfaceStyle::Glass => "Style: Acrylic",
        SurfaceStyle::Tonal => "Style: Mica",
    };
    draw_button(
        canvas,
        state,
        Rect::new(grid_x, mid_y, half_w, 30.0),
        surf_lbl,
        UiAction::ToggleSurfaceStyle,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(grid_x + half_w + gap, mid_y, half_w, 30.0),
        "HyperUI Settings",
        UiAction::ToggleOverlay(ActiveOverlay::Settings),
        false,
    );

    // Footer Power & System Actions (Sleep | Lock | Win Settings | Quit)
    let fy = panel.bottom() - 42.0;
    let fbw = (w - 32.0 - gap * 3.0) / 4.0;
    draw_button(
        canvas,
        state,
        Rect::new(grid_x, fy, fbw, 28.0),
        "Sleep",
        UiAction::SleepWorkstation,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(grid_x + (fbw + gap), fy, fbw, 28.0),
        "Lock",
        UiAction::LockWorkstation,
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(grid_x + (fbw + gap) * 2.0, fy, fbw, 28.0),
        "Settings",
        UiAction::OpenSystemUri("ms-settings:"),
        false,
    );
    draw_button(
        canvas,
        state,
        Rect::new(grid_x + (fbw + gap) * 3.0, fy, fbw, 28.0),
        "Quit",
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
    let w = 512.0f32.min(width - 24.0);
    let panel = Rect::new(width - BAR_MARGIN - w, y, w, h);
    state.active_overlay_rect = Some(panel);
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
                (state.config.glass_opacity.saturating_sub(50) as f32) / 50.0,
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
