//! Direct2D/DirectWrite UI views for HyperUI:
//! Single continuous smoky rain-glass bar with a flowing sinusoidal center wave arch
//! and curved 3D glass bubble dock orbs, paired with organic wavy frosted-glass panels.

use std::path::{Path, PathBuf};

use hyperui_render::{Canvas, FontWeight, TextAlign, WaveArch};
use hyperui_theme::{Point, Rect, Rgba, SurfaceStyle, ThemeMode, ThemePalette};
use hyperui_win32::media::MediaCommand;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};

use crate::calc;
use crate::config::BarEdge;
use crate::search;
use crate::state::{
    paths_match_app, ActiveOverlay, AppState, DashboardTab, DockContextInfo, DockOrbTarget,
    HitTarget, SettingsTab, StartCardTarget, UiAction,
};

pub const BAR_HEIGHT: f32 = 46.0;
pub const BAR_MARGIN: f32 = 18.0;
pub const BAR_HEADROOM: f32 = 34.0;
pub const OVERLAY_GAP: f32 = 26.0;

const DOCK_ORB: f32 = 38.0;
const DOCK_GAP: f32 = 9.0;
const ARCH_TOP_LIFT: f32 = 14.0;
const ARCH_BOT_LIFT: f32 = 5.5;

const GOLD: u32 = 0xF2BE54;
const GOLD_DEEP: u32 = 0xDF8E2B;
const PURPLE: u32 = 0x7C5CFF;
const PURPLE_BRIGHT: u32 = 0x8F6BFF;
const PURPLE_SOFT: u32 = 0xC7B8FF;

/// Compute the current overlay panel height (logical px) for host window sizing.
pub fn active_overlay_height(overlay: ActiveOverlay) -> f32 {
    match overlay {
        ActiveOverlay::None => 0.0,
        ActiveOverlay::Home => 502.0,
        ActiveOverlay::Start => 518.0,
        ActiveOverlay::Switcher => 260.0,
        ActiveOverlay::Clipboard => 320.0,
        ActiveOverlay::QuickSettings => 464.0,
        ActiveOverlay::Settings => 468.0,
        ActiveOverlay::DockMenu => 228.0,
    }
}

#[derive(Clone, Copy)]
struct BarAnchors {
    bar_right: f32,
    quick_cx: f32,
    home_cx: f32,
    start_cx: f32,
}

enum DockSlot {
    Window {
        hwnd: isize,
        title: String,
        active: bool,
        path: Option<PathBuf>,
        app_idx: Option<usize>,
    },
    PinnedApp {
        path: PathBuf,
        app_idx: Option<usize>,
        name: String,
    },
}

fn find_app_idx_for_path(state: &AppState, path: &Path) -> Option<usize> {
    state
        .apps
        .iter()
        .position(|a| paths_match_app(&a.path, path))
}

fn friendly_app_name(state: &AppState, path: &Path) -> String {
    if let Some(idx) = find_app_idx_for_path(state, path) {
        return state.apps[idx].name.clone();
    }
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("App")
        .to_string()
}

fn path_icon_key(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in path.to_string_lossy().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash ^ 0x3000_0000
}

/// Curated system app indices for dock fallback & Start pinned grid.
fn curated_pinned_apps(state: &AppState, limit: usize) -> Vec<(usize, String)> {
    const KEYWORDS: [&str; 8] = [
        "snipping",
        "edge",
        "terminal",
        "file explorer",
        "explorer",
        "notepad",
        "calculator",
        "paint",
    ];
    let mut picked: Vec<(usize, String)> = Vec::with_capacity(limit);
    for kw in KEYWORDS {
        if picked.len() >= limit {
            break;
        }
        if let Some((idx, app)) = state.apps.iter().enumerate().find(|(i, a)| {
            !picked.iter().any(|(pi, _)| pi == i) && a.name.to_ascii_lowercase().contains(kw)
        }) {
            picked.push((idx, app.name.clone()));
        }
    }
    for (idx, app) in state.apps.iter().enumerate() {
        if picked.len() >= limit {
            break;
        }
        if !picked.iter().any(|(pi, _)| *pi == idx) {
            picked.push((idx, app.name.clone()));
        }
    }
    picked
}

fn collect_dock_slots(state: &AppState, width: f32) -> Vec<DockSlot> {
    if !state.config.show_apps_island {
        return Vec::new();
    }
    let cap = if width < 1140.0 {
        3
    } else if width < 1360.0 {
        4
    } else {
        5
    };
    let mut slots: Vec<DockSlot> = Vec::with_capacity(cap);
    let mut claimed_hwnds: Vec<isize> = Vec::new();

    // 1. Pinned taskbar apps first (bound to their running window if open)
    for pinned_str in &state.config.pinned_taskbar {
        if slots.len() >= cap {
            break;
        }
        let pinned_path = PathBuf::from(pinned_str);
        let app_idx = find_app_idx_for_path(state, &pinned_path);
        let name = friendly_app_name(state, &pinned_path);
        let lower_name = name.to_ascii_lowercase();

        let matched_win = state.windows.iter().find(|w| {
            if claimed_hwnds.contains(&w.hwnd) {
                return false;
            }
            if let Some(Some(exe)) = state.pid_paths.get(&w.pid) {
                if paths_match_app(exe, &pinned_path) {
                    return true;
                }
            }
            !lower_name.is_empty() && w.title.to_ascii_lowercase().contains(&lower_name)
        });

        if let Some(w) = matched_win {
            claimed_hwnds.push(w.hwnd);
            slots.push(DockSlot::Window {
                hwnd: w.hwnd,
                title: w.title.clone(),
                active: w.is_active,
                path: Some(pinned_path),
                app_idx,
            });
        } else {
            slots.push(DockSlot::PinnedApp {
                path: pinned_path,
                app_idx,
                name,
            });
        }
    }

    // 2. Remaining open windows not already represented by a taskbar pin
    for w in &state.windows {
        if slots.len() >= cap {
            break;
        }
        if claimed_hwnds.contains(&w.hwnd) {
            continue;
        }
        let path = state.pid_paths.get(&w.pid).and_then(|p| p.clone());
        let app_idx = path.as_deref().and_then(|p| find_app_idx_for_path(state, p));
        slots.push(DockSlot::Window {
            hwnd: w.hwnd,
            title: w.title.clone(),
            active: w.is_active,
            path,
            app_idx,
        });
    }

    // 3. Fallback curated orbs in showcase mode or before pins are initialized
    let min_slots = if state.showcase_mode || !state.config.pins_initialized {
        3.min(cap)
    } else {
        0
    };
    if slots.len() < min_slots {
        for (app_idx, name) in curated_pinned_apps(state, min_slots * 2) {
            if slots.len() >= min_slots {
                break;
            }
            let app_path = state.apps[app_idx].path.clone();
            let already = slots.iter().any(|s| match s {
                DockSlot::Window { path, .. } => path
                    .as_deref()
                    .map(|p| paths_match_app(p, &app_path))
                    .unwrap_or(false),
                DockSlot::PinnedApp { path, .. } => paths_match_app(path, &app_path),
            });
            if !already {
                slots.push(DockSlot::PinnedApp {
                    path: app_path,
                    app_idx: Some(app_idx),
                    name,
                });
            }
        }
    }
    slots
}

fn wave_bar_rect(state: &AppState, width: f32, y: f32) -> (Rect, usize, f32) {
    let n_apps = collect_dock_slots(state, width).len();
    let n_orbs = 2
        + n_apps
        + usize::from(state.config.show_clipboard_btn)
        + usize::from(state.config.show_switcher_btn);
    let group_w = n_orbs as f32 * DOCK_ORB + (n_orbs.saturating_sub(1)) as f32 * DOCK_GAP;

    let left_need: f32 = if state.config.show_telemetry {
        346.0
    } else {
        178.0
    };
    let right_need = if state.config.show_media_pill {
        368.0
    } else {
        152.0
    };
    let wing_w = left_need.max(right_need);
    let desired_w = group_w + wing_w * 2.0;
    let max_w = (width - BAR_MARGIN * 2.0).max(320.0);
    let w = desired_w.clamp(360.0f32.min(max_w), max_w.min(1380.0));
    (
        Rect::new((width - w) * 0.5, y, w, BAR_HEIGHT),
        n_orbs,
        group_w,
    )
}

/// Fallback static bar bounds helper used by Settings panel.
fn bar_rect(width: f32, y: f32) -> Rect {
    let max_w = (width - BAR_MARGIN * 2.0).max(320.0);
    let w = 1060.0f32.clamp(360.0f32.min(max_w), max_w);
    Rect::new((width - w) * 0.5, y, w, BAR_HEIGHT)
}

fn compute_bar_anchors(state: &AppState, width: f32) -> BarAnchors {
    let (bar, _, _) = wave_bar_rect(state, width, 0.0);
    BarAnchors {
        bar_right: bar.right(),
        quick_cx: bar.x + 172.0,
        start_cx: bar.center().x,
        home_cx: bar.right() - 184.0,
    }
}

fn clamp_panel_x(center_x: f32, panel_w: f32, screen_w: f32) -> f32 {
    (center_x - panel_w * 0.5)
        .max(BAR_MARGIN)
        .min((screen_w - BAR_MARGIN - panel_w).max(BAR_MARGIN))
}

/// Render the entire HyperUI surface (bar + active overlay) and rebuild hit targets.
pub fn render_ui(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, height: f32) {
    state.hit_targets.clear();
    state.interactive_regions.clear();
    state.switcher_thumb_slots.clear();
    state.volume_slider_rects.clear();
    state.volume_scroll_rects.clear();
    state.dock_orb_targets.clear();
    state.start_card_targets.clear();
    state.start_scroll_rect = None;
    state.brightness_slider_rect = None;
    state.media_seek_rect = None;
    state.active_overlay_rect = None;

    // Pre-populate cached exe paths for open windows (one Win32 query per PID).
    let pids: Vec<u32> = state.windows.iter().map(|w| w.pid).collect();
    for pid in pids {
        let _ = state.window_exe_path(pid);
    }

    let reveal = if state.config.auto_hide {
        state.bar_reveal.value().clamp(0.0, 1.0)
    } else {
        1.0
    };
    let slide_px = (1.0 - reveal) * (BAR_HEIGHT + BAR_MARGIN + ARCH_TOP_LIFT + 6.0);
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
        let anchors = compute_bar_anchors(state, width);
        let panel_h = active_overlay_height(active_ov);
        let panel_y = match state.config.bar_edge {
            BarEdge::Bottom => (base_bar_y - OVERLAY_GAP - panel_h).max(BAR_MARGIN),
            BarEdge::Top => base_bar_y + BAR_HEIGHT + OVERLAY_GAP,
        };
        let origin_x = match active_ov {
            ActiveOverlay::QuickSettings => anchors.quick_cx,
            ActiveOverlay::Home => anchors.home_cx,
            ActiveOverlay::Start => anchors.start_cx,
            ActiveOverlay::Settings => anchors.bar_right - 220.0,
            ActiveOverlay::Clipboard => anchors.start_cx,
            ActiveOverlay::DockMenu => state
                .dock_menu
                .as_ref()
                .map(|m| m.anchor_x)
                .unwrap_or(anchors.start_cx),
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
// Single Flowing Wave-Arch Liquid-Glass Bar
//   [ CPU 15% ~~~ ] | 📶 🔊 🔋 80%   ( ⊞  apps…  ⚙  ◔ )   [ 🎵 Title / Now Playing || ] | Mon 28 • 13:13
// ============================================================================

fn bar_glass_bg(p: &ThemePalette) -> Rgba {
    if p.is_dark {
        Rgba::from_hex(0x212B3B).with_alpha((p.surface_elevated.a * 0.92).clamp(0.60, 0.80))
    } else {
        p.surface_elevated
            .with_alpha((p.surface_elevated.a * 0.92).clamp(0.66, 0.88))
    }
}

/// Glossy inner 3D glass capsule used for the left CPU well and right Media well.
fn draw_recessed_capsule(canvas: &Canvas<'_>, p: &ThemePalette, rect: Rect, hovered: bool) {
    let r = rect.h * 0.5;
    let (top, bot) = if p.is_dark {
        (
            Rgba::from_hex(0x0F1622).with_alpha(0.34),
            Rgba::from_hex(0x3B495E).with_alpha(0.26),
        )
    } else {
        (Rgba::BLACK.with_alpha(0.07), Rgba::WHITE.with_alpha(0.45))
    };
    canvas.fill_rounded_vgradient(rect, r, top, bot);
    // Soft inner top glass sheen
    canvas.fill_rounded_vgradient(
        Rect::new(
            rect.x + 6.0,
            rect.y + 1.5,
            (rect.w - 12.0).max(0.0),
            rect.h * 0.42,
        ),
        r * 0.5,
        Rgba::WHITE.with_alpha(if p.is_dark { 0.13 } else { 0.35 }),
        Rgba::WHITE.with_alpha(0.0),
    );
    if hovered {
        canvas.fill_rounded_rect(rect, r, Rgba::WHITE.with_alpha(0.07));
    }
    canvas.stroke_rounded_rect(
        rect.inset(0.5, 0.5),
        r,
        1.1,
        Rgba::WHITE.with_alpha(if hovered {
            0.48
        } else if p.is_dark {
            0.32
        } else {
            0.62
        }),
    );
}

fn draw_bar_divider(canvas: &Canvas<'_>, p: &ThemePalette, x: f32, cy: f32) {
    canvas.draw_line(
        Point::new(x, cy - 10.5),
        Point::new(x, cy + 10.5),
        1.0,
        if p.is_dark {
            Rgba::WHITE.with_alpha(0.20)
        } else {
            Rgba::BLACK.with_alpha(0.14)
        },
    );
}

/// 4-segment horizontal battery icon (`[||||]▪`) matching the status cluster in the reference bar.
fn draw_segmented_battery(canvas: &Canvas<'_>, r: Rect, pct: u8, outline: Rgba, bar_fill: Rgba) {
    let body = Rect::new(r.x, r.y, r.w - 2.5, r.h);
    canvas.stroke_rounded_rect(body, 3.0, 1.3, outline);
    canvas.fill_rounded_rect(
        Rect::new(body.right() + 0.8, body.center().y - 2.6, 1.8, 5.2),
        0.9,
        outline,
    );
    let bars = if pct == 0 {
        0
    } else {
        ((pct as usize * 4).div_ceil(100)).clamp(1, 4)
    };
    let inner_x = body.x + 2.4;
    let inner_w = body.w - 4.8;
    let gap = 1.3;
    let seg_w = ((inner_w - gap * 3.0) / 4.0).max(1.5);
    for i in 0..bars {
        canvas.fill_rounded_rect(
            Rect::new(
                inner_x + i as f32 * (seg_w + gap),
                body.y + 2.4,
                seg_w,
                body.h - 4.8,
            ),
            0.8,
            bar_fill,
        );
    }
}

/// Draw a cached window icon via the GPU D2D cache (zero clones on cache hit).
fn draw_window_icon(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    hwnd: isize,
    rect: Rect,
) -> bool {
    let key = (hwnd as u64) ^ 0x1000_0000;
    if canvas.draw_cached_icon(key, rect) {
        return true;
    }
    if let Some(icon) = state.ensure_window_icon(hwnd) {
        let size = icon.bitmap.size;
        let bgra = icon.bitmap.bgra.clone();
        canvas.draw_bgra_icon(key, rect, size, &bgra);
        true
    } else {
        false
    }
}

/// Draw a cached Start Menu app icon via the GPU D2D cache.
fn draw_app_icon(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    app_idx: usize,
    rect: Rect,
) -> bool {
    let key = (app_idx as u64) ^ 0x2000_0000;
    if canvas.draw_cached_icon(key, rect) {
        return true;
    }
    if let Some(icon) = state.ensure_app_icon(app_idx) {
        let size = icon.bitmap.size;
        let bgra = icon.bitmap.bgra.clone();
        canvas.draw_bgra_icon(key, rect, size, &bgra);
        true
    } else {
        false
    }
}

/// Draw a cached arbitrary file/shortcut icon via the GPU D2D cache.
fn draw_path_icon(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    path: &Path,
    rect: Rect,
) -> bool {
    let key = path_icon_key(path);
    if canvas.draw_cached_icon(key, rect) {
        return true;
    }
    if let Some(icon) = state.ensure_path_icon(path) {
        let size = icon.bitmap.size;
        let bgra = icon.bitmap.bgra.clone();
        canvas.draw_bgra_icon(key, rect, size, &bgra);
        true
    } else {
        false
    }
}

/// Sculpted 3D liquid-glass bubble orb with upper-left specular reflection and coloured bottom refraction glow.
fn draw_glass_bubble_orb(
    canvas: &Canvas<'_>,
    p: &ThemePalette,
    c: Point,
    r: f32,
    tint: Option<Rgba>,
    hovered: bool,
    active: bool,
) {
    // 1. Soft elevation shadow beneath the glass sphere
    canvas.fill_circle(
        Point::new(c.x, c.y + 2.4),
        r + 1.0,
        Rgba::BLACK.with_alpha(if p.is_dark { 0.26 } else { 0.12 }),
    );

    // 2. Outer + lower-hemisphere refracted colour glow
    if let Some(col) = tint {
        let glow_a = if active {
            0.52
        } else if hovered {
            0.42
        } else {
            0.32
        };
        canvas.fill_radial_glow(
            Point::new(c.x, c.y + r * 0.34),
            r + 5.5,
            r + 4.5,
            &[(0.0, col.with_alpha(glow_a)), (1.0, col.with_alpha(0.0))],
        );
    }

    // 3. Translucent crystal glass sphere body
    let rect = Rect::new(c.x - r, c.y - r, r * 2.0, r * 2.0);
    let top_fill = if p.is_dark {
        Rgba::from_hex(0xE8F1FF).with_alpha(if hovered { 0.26 } else { 0.19 })
    } else {
        Rgba::WHITE.with_alpha(0.78)
    };
    let bot_fill = match tint {
        Some(col) => col.with_alpha(if active { 0.34 } else { 0.22 }),
        None if p.is_dark => Rgba::from_hex(0x7E93B0).with_alpha(0.14),
        None => Rgba::from_hex(0xCBD5E1).with_alpha(0.35),
    };
    canvas.fill_rounded_vgradient(rect, r, top_fill, bot_fill);

    // 4. Upper-left curved specular highlight cap (3D bubble reflection)
    canvas.fill_radial_glow(
        Point::new(c.x - r * 0.22, c.y - r * 0.36),
        r * 0.78,
        r * 0.56,
        &[
            (
                0.0,
                Rgba::WHITE.with_alpha(if p.is_dark { 0.44 } else { 0.70 }),
            ),
            (0.65, Rgba::WHITE.with_alpha(0.12)),
            (1.0, Rgba::WHITE.with_alpha(0.0)),
        ],
    );

    // 5. Crisp glass bubble rim + bottom coloured specular arc
    let rim_col = match tint {
        Some(col) if active || hovered => col.mix(Rgba::WHITE, 0.45).with_alpha(0.82),
        Some(col) => col.mix(Rgba::WHITE, 0.55).with_alpha(0.58),
        None => Rgba::WHITE.with_alpha(if hovered { 0.65 } else { 0.46 }),
    };
    canvas.stroke_circle(c, r - 0.5, 1.15, rim_col);
}

/// Golden 2×2 rounded-square Start glyph inside the leftmost glass bubble orb.
fn draw_gold_start_glyph(canvas: &Canvas<'_>, c: Point, size: f32) {
    let gap = 2.4;
    let cell = (size - gap) * 0.5;
    for i in 0..4 {
        let cx = c.x - size * 0.5 + (i % 2) as f32 * (cell + gap);
        let cy = c.y - size * 0.5 + (i / 2) as f32 * (cell + gap);
        canvas.fill_rounded_vgradient(
            Rect::new(cx, cy, cell, cell),
            2.1,
            Rgba::from_hex(GOLD).mix(Rgba::WHITE, 0.28),
            Rgba::from_hex(GOLD_DEEP),
        );
    }
}

/// Crisp white cloud glyph used in the Home weather badge.
fn draw_cloud_icon(canvas: &Canvas<'_>, r: Rect, color: Rgba) {
    let cx = r.center().x;
    let cy = r.center().y + 0.8;
    canvas.fill_circle(Point::new(cx - 3.0, cy + 0.8), 3.0, color);
    canvas.fill_circle(Point::new(cx + 0.2, cy - 0.6), 3.9, color);
    canvas.fill_circle(Point::new(cx + 3.6, cy + 1.0), 2.7, color);
    canvas.fill_rounded_rect(Rect::new(cx - 5.2, cy + 0.6, 11.0, 3.3), 1.6, color);
}

fn render_bar(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32) {
    let p = state.palette;
    let h = BAR_HEIGHT;
    let upward = state.config.bar_edge == BarEdge::Bottom;
    let dir = if upward { -1.0f32 } else { 1.0f32 };

    let show_cpu = state.config.show_telemetry;
    let show_media = state.config.show_media_pill;
    let show_clip = state.config.show_clipboard_btn;
    let show_orb = state.config.show_switcher_btn;
    let dock_slots = collect_dock_slots(state, width);

    let (bar, _n_orbs, group_w) = wave_bar_rect(state, width, y);
    let cy = bar.center().y;

    let arch = WaveArch {
        center_x: bar.center().x,
        half_span: group_w * 0.5 + 42.0,
        top_lift: ARCH_TOP_LIFT,
        bottom_lift: ARCH_BOT_LIFT,
        upward,
    };
    canvas.liquid_wave_bar(bar, arch, bar_glass_bg(&p), p.accent, p.is_dark);

    let full_bounds = if upward {
        Rect::new(bar.x, bar.y - ARCH_TOP_LIFT, bar.w, h + ARCH_TOP_LIFT)
    } else {
        Rect::new(bar.x, bar.y, bar.w, h + ARCH_TOP_LIFT)
    };
    state.interactive_regions.push(full_bounds);

    // -------------------------------------------------------------------------
    // LEFT WING: Recessed Glossy CPU Well  |  Wi-Fi · Speaker · Battery 80%
    // -------------------------------------------------------------------------
    let arch_inner_left = arch.center_x - group_w * 0.5 - 16.0;
    let mut lx = bar.x + 7.0;
    if show_cpu {
        let cpu_w = 158.0f32.min((arch_inner_left - lx - 148.0).max(116.0));
        let cpu_r = Rect::new(lx, bar.y + 6.0, cpu_w, h - 12.0);
        let hov = push_hit(state, cpu_r, UiAction::ToggleOverlay(ActiveOverlay::Home));
        draw_recessed_capsule(canvas, &p, cpu_r, hov);

        canvas.draw_cpu_icon(
            Rect::new(cpu_r.x + 13.0, cy - 8.0, 16.0, 16.0),
            p.text_primary.with_alpha(0.88),
        );
        canvas.draw_text(
            &format!("{:.0}%", state.telemetry.cpu_percent),
            Rect::new(cpu_r.x + 34.0, cpu_r.y, 36.0, cpu_r.h),
            12.8,
            FontWeight::SemiBold,
            TextAlign::Left,
            p.text_primary,
        );
        let spark_r = Rect::new(
            cpu_r.x + 72.0,
            cpu_r.y + 9.0,
            (cpu_r.w - 86.0).max(24.0),
            cpu_r.h - 18.0,
        );
        canvas.fill_radial_glow(
            spark_r.center(),
            spark_r.w * 0.55,
            10.0,
            &[
                (0.0, Rgba::from_hex(GOLD_DEEP).with_alpha(0.24)),
                (1.0, Rgba::from_hex(GOLD_DEEP).with_alpha(0.0)),
            ],
        );
        canvas.draw_sparkline(spark_r, &state.cpu_history, Rgba::from_hex(GOLD));

        lx = cpu_r.right() + 14.0;
        draw_bar_divider(canvas, &p, lx, cy);
        lx += 12.0;
    }

    // Status icons cluster (opens Quick Settings)
    {
        let status_w = (arch_inner_left - lx).clamp(112.0, 146.0);
        let status_r = Rect::new(lx, bar.y + 6.0, status_w, h - 12.0);
        state.volume_scroll_rects.push(status_r);
        let hov = push_hit(
            state,
            status_r,
            UiAction::ToggleOverlay(ActiveOverlay::QuickSettings),
        );
        if state.overlay == ActiveOverlay::QuickSettings {
            canvas.fill_rounded_rect(status_r, status_r.h * 0.5, Rgba::WHITE.with_alpha(0.12));
        } else if hov {
            canvas.fill_rounded_rect(status_r, status_r.h * 0.5, p.surface_hover);
        }

        let mut sx = status_r.x + 8.0;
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
        sx += 27.0;

        canvas.draw_speaker_icon(
            Rect::new(sx, cy - 7.5, 16.0, 15.0),
            state.audio.muted,
            if state.audio.muted {
                p.text_muted
            } else {
                p.text_primary
            },
        );
        sx += 27.0;

        let bat_pct = state.telemetry.battery_percent.unwrap_or(80);
        let bat_fill = if state.telemetry.on_ac_power && state.telemetry.battery_percent.is_some() {
            p.success
        } else if bat_pct <= 20 {
            p.danger
        } else {
            p.text_primary
        };
        draw_segmented_battery(
            canvas,
            Rect::new(sx, cy - 6.0, 22.0, 12.0),
            bat_pct,
            p.text_primary.with_alpha(0.85),
            bat_fill,
        );
        canvas.draw_text(
            &format!("{}%", bat_pct),
            Rect::new(sx + 27.0, bar.y, 38.0, h),
            12.5,
            FontWeight::Medium,
            TextAlign::Left,
            p.text_primary,
        );
    }

    // -------------------------------------------------------------------------
    // RIGHT WING: Recessed Glossy Media Well  |  Mon 28 • 13:13
    // -------------------------------------------------------------------------
    let (time_str, date_str) =
        local_clock_strings(state.config.clock_24h, state.config.show_seconds);
    let time_w = match (state.config.clock_24h, state.config.show_seconds) {
        (true, false) => 40.0,
        (true, true) => 60.0,
        (false, false) => 60.0,
        (false, true) => 80.0,
    };
    let (date_w, dot_w) = if state.config.show_clock_date {
        (52.0, 14.0)
    } else {
        (0.0, 0.0)
    };
    let clock_inner = date_w + dot_w + time_w;
    let clock_r = Rect::new(
        bar.right() - 12.0 - clock_inner - 16.0,
        bar.y + 6.0,
        clock_inner + 20.0,
        h - 12.0,
    );
    let clock_hov = push_hit(state, clock_r, UiAction::ToggleOverlay(ActiveOverlay::Home));
    if state.overlay == ActiveOverlay::Home {
        canvas.fill_rounded_rect(clock_r, clock_r.h * 0.5, Rgba::WHITE.with_alpha(0.12));
    } else if clock_hov {
        canvas.fill_rounded_rect(clock_r, clock_r.h * 0.5, p.surface_hover);
    }
    let mut tx = clock_r.x + 10.0;
    if state.config.show_clock_date {
        canvas.draw_text(
            &date_str,
            Rect::new(tx, bar.y, date_w, h),
            12.2,
            FontWeight::Medium,
            TextAlign::Right,
            p.text_primary.with_alpha(0.88),
        );
        tx += date_w;
        canvas.fill_circle(Point::new(tx + dot_w * 0.5, cy), 1.5, p.text_secondary);
        tx += dot_w;
    }
    canvas.draw_text(
        &time_str,
        Rect::new(tx, bar.y, time_w, h),
        12.8,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );

    let right_div_x = clock_r.x - 10.0;
    draw_bar_divider(canvas, &p, right_div_x, cy);

    let arch_inner_right = arch.center_x + group_w * 0.5 + 18.0;
    let media_avail = right_div_x - 14.0 - arch_inner_right;
    if show_media && media_avail > 116.0 {
        let mw = media_avail.min(224.0);
        let media_r = Rect::new(right_div_x - 14.0 - mw, bar.y + 6.0, mw, h - 12.0);
        state.volume_scroll_rects.push(media_r);

        let focus_alert = state.is_focus_alert_active();
        let has_media = focus_alert
            || state.focus_running
            || (state.media.has_session && !state.media.title.is_empty());

        if has_media {
            let action = if focus_alert {
                UiAction::DismissFocusAlert
            } else {
                UiAction::ToggleOverlay(ActiveOverlay::Home)
            };
            let hov = push_hit(state, media_r, action);
            draw_recessed_capsule(canvas, &p, media_r, hov);

            let badge_c = Point::new(media_r.x + 17.0, cy);
            let br = 12.5;
            if focus_alert {
                canvas.fill_circle(badge_c, br, p.success);
                draw_glyph(
                    canvas,
                    Glyph::Check,
                    Rect::new(badge_c.x - 6.5, badge_c.y - 6.5, 13.0, 13.0),
                    Rgba::from_hex(0x0B1014),
                    p.success,
                );
            } else if state.focus_running {
                canvas.fill_circle(badge_c, br, Rgba::from_hex(GOLD));
                let total = (state.config.focus_minutes.max(1) * 60) as f32;
                let frac = (state.focus_remaining_secs as f32 / total).clamp(0.05, 1.0);
                canvas.draw_ring_gauge(
                    badge_c,
                    6.2,
                    frac,
                    Rgba::BLACK.with_alpha(0.28),
                    Rgba::from_hex(0x0B1014),
                );
            } else if let Some((art_key, bmp)) = state.media_art.as_ref() {
                let art_r = Rect::new(badge_c.x - br, badge_c.y - br, br * 2.0, br * 2.0);
                canvas.draw_bgra_rounded(*art_key, art_r, br, bmp.size, &bmp.bgra);
                canvas.stroke_circle(badge_c, br, 1.0, Rgba::WHITE.with_alpha(0.45));
            } else {
                canvas.fill_radial_glow(
                    badge_c,
                    br,
                    br,
                    &[
                        (0.0, Rgba::from_hex(0xFDE68A)),
                        (0.55, Rgba::from_hex(0xFB7185)),
                        (1.0, Rgba::from_hex(PURPLE)),
                    ],
                );
                canvas.draw_music_icon(
                    Rect::new(badge_c.x - 7.0, badge_c.y - 7.0, 14.0, 14.0),
                    Rgba::WHITE,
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
                    format!("Focus {:02}:{:02}", mins, secs),
                    "Deep work".to_string(),
                )
            } else {
                let sub = if state.media.is_playing {
                    "Now Playing".to_string()
                } else if !state.media.artist.is_empty() {
                    truncate(&state.media.artist, 22)
                } else {
                    "Paused".to_string()
                };
                (truncate(&state.media.title, 22), sub)
            };

            let mtx = media_r.x + 35.0;
            let mtw = (media_r.w - if focus_alert { 44.0 } else { 66.0 }).max(28.0);
            canvas.draw_text(
                &title,
                Rect::new(mtx, media_r.y + 2.5, mtw, 16.0),
                11.5,
                FontWeight::Bold,
                TextAlign::Left,
                p.text_primary,
            );
            canvas.draw_text(
                &subtitle,
                Rect::new(mtx, media_r.y + 17.5, mtw, 14.0),
                10.0,
                FontWeight::Regular,
                TextAlign::Left,
                p.text_secondary,
            );

            if !focus_alert {
                let ctrl_r = Rect::new(
                    media_r.right() - 29.0,
                    media_r.y + 5.0,
                    22.0,
                    media_r.h - 10.0,
                );
                let chov = push_hit(
                    state,
                    ctrl_r,
                    if state.focus_running {
                        UiAction::ToggleFocusTimer
                    } else {
                        UiAction::Media(MediaCommand::TogglePlayPause)
                    },
                );
                if chov {
                    canvas.fill_circle(ctrl_r.center(), 11.0, p.surface_hover);
                }
                if state.focus_running || state.media.is_playing {
                    canvas.draw_pause_icon(ctrl_r.inset(5.5, 5.5), p.text_primary);
                } else {
                    canvas.draw_play_icon(ctrl_r.inset(5.5, 5.5), p.text_primary);
                }
            }
        } else {
            // Glossy recessed inline volume slider capsule when no media session is active
            draw_recessed_capsule(canvas, &p, media_r, false);
            let mute_r = Rect::new(media_r.x + 5.0, media_r.y + 4.0, 26.0, media_r.h - 8.0);
            if push_hit(state, mute_r, UiAction::ToggleMute) {
                canvas.fill_circle(mute_r.center(), 12.0, p.surface_hover);
            }
            canvas.draw_speaker_icon(
                Rect::new(mute_r.x + 5.0, cy - 7.0, 15.0, 14.0),
                state.audio.muted,
                if state.audio.muted {
                    p.text_muted
                } else {
                    p.text_primary
                },
            );
            let track_x = media_r.x + 36.0;
            let track_w = (media_r.w - 80.0).max(36.0);
            let track_r = Rect::new(track_x, cy - 2.5, track_w, 5.0);
            let slider_hit = Rect::new(track_x, media_r.y, track_w, media_r.h);
            state.volume_slider_rects.push(slider_hit);
            let frac = if state.audio.muted {
                0.0
            } else {
                state.audio.volume_percent as f32 / 100.0
            };
            canvas.progress_bar(
                track_r,
                frac,
                Rgba::WHITE.with_alpha(0.14),
                Rgba::from_hex(GOLD),
            );
            let kc = Point::new(track_r.x + track_r.w * frac.clamp(0.0, 1.0), cy);
            canvas.fill_circle(kc, 5.0, Rgba::WHITE);
            let vol_lbl = if state.audio.muted {
                "Mute".to_string()
            } else {
                format!("{}%", state.audio.volume_percent)
            };
            canvas.draw_text(
                &vol_lbl,
                Rect::new(media_r.right() - 42.0, media_r.y, 32.0, media_r.h),
                11.2,
                FontWeight::SemiBold,
                TextAlign::Right,
                p.text_primary,
            );
        }
    }

    // -------------------------------------------------------------------------
    // CENTER WAVE-ARCH DOCK: 3D Glass Bubble Orbs Following the Wave Curve!
    //   ( Start [gold] · Running/Pinned Apps [icon-tinted] · Clip · Gear · Ring [gold] )
    // -------------------------------------------------------------------------
    let r = DOCK_ORB * 0.5;
    let arch_mid_lift = (ARCH_TOP_LIFT + ARCH_BOT_LIFT) * 0.5;
    let orb_y_at = |orb_x: f32, extra_lift: f32| -> f32 {
        let u = ((orb_x - arch.center_x) / arch.half_span).clamp(-1.0, 1.0);
        let bell = 0.5 * (1.0 + (u * std::f32::consts::PI).cos());
        cy + dir * (arch_mid_lift * bell + extra_lift)
    };

    let mut bx = arch.center_x - group_w * 0.5 + r;
    let gold_tint = Rgba::from_hex(GOLD);
    let mut orb_tips: Vec<Point> = Vec::new();

    // 1. Start Orb (warm gold glass bubble)
    {
        const KEY: u64 = 0xF000_0001;
        let lift = state.dock_hover_level(KEY);
        let base_y = orb_y_at(bx, 0.0);
        let c = Point::new(bx, orb_y_at(bx, 4.5 * lift));
        let rr = r + 2.2 * lift;
        let hit = Rect::new(bx - r, base_y - r, DOCK_ORB, DOCK_ORB);
        state.dock_orb_targets.push(DockOrbTarget {
            rect: hit,
            key: KEY,
            label: "Start".to_string(),
            hwnd: None,
            context: None,
        });
        orb_tips.push(Point::new(c.x, c.y + dir * (rr + 13.0)));
        let on = state.overlay == ActiveOverlay::Start;
        let hov = push_hit(state, hit, UiAction::ToggleOverlay(ActiveOverlay::Start));
        draw_glass_bubble_orb(canvas, &p, c, rr, Some(gold_tint), hov, on);
        draw_gold_start_glyph(canvas, c, 15.0 + 1.8 * lift);
        bx += DOCK_ORB + DOCK_GAP;
    }

    // 2. App Orbs (curved along the crest of the wave arch, tinted by each icon's own colour!)
    for slot in dock_slots {
        match slot {
            DockSlot::Window {
                hwnd,
                title,
                active,
                path,
                app_idx,
            } => {
                let key = hwnd as u64;
                let lift = state.dock_hover_level(key);
                let base_y = orb_y_at(bx, 0.0);
                let c = Point::new(bx, orb_y_at(bx, 4.5 * lift));
                let rr = r + 2.2 * lift;
                let hit = Rect::new(bx - r, base_y - r, DOCK_ORB, DOCK_ORB);
                state.dock_orb_targets.push(DockOrbTarget {
                    rect: hit,
                    key,
                    label: title.clone(),
                    hwnd: Some(hwnd),
                    context: Some(DockContextInfo {
                        name: title.clone(),
                        path,
                        hwnd: Some(hwnd),
                        app_idx,
                        anchor_x: bx,
                    }),
                });
                let hov = push_hit(state, hit, UiAction::ActivateWindow(hwnd));

                let tint = state
                    .ensure_window_icon(hwnd)
                    .and_then(|c| c.tint)
                    .or(Some(p.accent));
                draw_glass_bubble_orb(canvas, &p, c, rr, tint, hov, active);

                let icon_sz = 21.0 + 2.5 * lift;
                let icon_r = Rect::new(c.x - icon_sz * 0.5, c.y - icon_sz * 0.5, icon_sz, icon_sz);
                if !draw_window_icon(canvas, state, hwnd, icon_r) {
                    draw_monogram_icon(canvas, &p, icon_r, &title);
                }

                orb_tips.push(Point::new(c.x, c.y + dir * (rr + 13.0)));
                bx += DOCK_ORB + DOCK_GAP;
            }
            DockSlot::PinnedApp {
                path,
                app_idx,
                name,
            } => {
                let key = path_icon_key(&path);
                let lift = state.dock_hover_level(key);
                let base_y = orb_y_at(bx, 0.0);
                let c = Point::new(bx, orb_y_at(bx, 4.5 * lift));
                let rr = r + 2.2 * lift;
                let hit = Rect::new(bx - r, base_y - r, DOCK_ORB, DOCK_ORB);
                state.dock_orb_targets.push(DockOrbTarget {
                    rect: hit,
                    key,
                    label: name.clone(),
                    hwnd: None,
                    context: Some(DockContextInfo {
                        name: name.clone(),
                        path: Some(path.clone()),
                        hwnd: None,
                        app_idx,
                        anchor_x: bx,
                    }),
                });
                let action = match app_idx {
                    Some(idx) => UiAction::LaunchApp(idx),
                    None => UiAction::LaunchPath(path.clone()),
                };
                let hov = push_hit(state, hit, action);

                let tint = match app_idx {
                    Some(idx) => state.ensure_app_icon(idx).and_then(|c| c.tint),
                    None => state.ensure_path_icon(&path).and_then(|c| c.tint),
                };
                draw_glass_bubble_orb(canvas, &p, c, rr, tint, hov, false);

                let icon_sz = 21.0 + 2.5 * lift;
                let icon_r = Rect::new(c.x - icon_sz * 0.5, c.y - icon_sz * 0.5, icon_sz, icon_sz);
                let drew = match app_idx {
                    Some(idx) => draw_app_icon(canvas, state, idx, icon_r),
                    None => draw_path_icon(canvas, state, &path, icon_r),
                };
                if !drew {
                    draw_monogram_icon(canvas, &p, icon_r, &name);
                }
                orb_tips.push(Point::new(c.x, c.y + dir * (rr + 13.0)));
                bx += DOCK_ORB + DOCK_GAP;
            }
        }
    }

    // 3. Optional Clipboard Orb
    if show_clip {
        const KEY: u64 = 0xF000_0002;
        let lift = state.dock_hover_level(KEY);
        let base_y = orb_y_at(bx, 0.0);
        let c = Point::new(bx, orb_y_at(bx, 4.5 * lift));
        let rr = r + 2.2 * lift;
        let hit = Rect::new(bx - r, base_y - r, DOCK_ORB, DOCK_ORB);
        state.dock_orb_targets.push(DockOrbTarget {
            rect: hit,
            key: KEY,
            label: "Clipboard".to_string(),
            hwnd: None,
            context: None,
        });
        let on = state.overlay == ActiveOverlay::Clipboard;
        let hov = push_hit(
            state,
            hit,
            UiAction::ToggleOverlay(ActiveOverlay::Clipboard),
        );
        draw_glass_bubble_orb(canvas, &p, c, rr, None, hov, on);
        let sz = 17.0 + 1.8 * lift;
        canvas.draw_clipboard_icon(
            Rect::new(c.x - sz * 0.5, c.y - sz * 0.5, sz, sz),
            p.text_primary,
        );
        orb_tips.push(Point::new(c.x, c.y + dir * (rr + 13.0)));
        bx += DOCK_ORB + DOCK_GAP;
    }

    // 4. Settings Gear Orb (icy silver-white 3D glass bubble)
    {
        const KEY: u64 = 0xF000_0003;
        let lift = state.dock_hover_level(KEY);
        let base_y = orb_y_at(bx, 0.0);
        let c = Point::new(bx, orb_y_at(bx, 4.5 * lift));
        let rr = r + 2.2 * lift;
        let hit = Rect::new(bx - r, base_y - r, DOCK_ORB, DOCK_ORB);
        state.dock_orb_targets.push(DockOrbTarget {
            rect: hit,
            key: KEY,
            label: "Settings".to_string(),
            hwnd: None,
            context: None,
        });
        let on = state.overlay == ActiveOverlay::Settings;
        let hov = push_hit(state, hit, UiAction::ToggleOverlay(ActiveOverlay::Settings));
        draw_glass_bubble_orb(canvas, &p, c, rr, None, hov, on);
        let sz = 18.0 + 1.8 * lift;
        canvas.draw_gear_icon(
            Rect::new(c.x - sz * 0.5, c.y - sz * 0.5, sz, sz),
            p.text_primary.with_alpha(0.92),
        );
        orb_tips.push(Point::new(c.x, c.y + dir * (rr + 13.0)));
        bx += DOCK_ORB + DOCK_GAP;
    }

    // 5. Switcher / RAM Golden Ring Gauge Orb
    if show_orb {
        const KEY: u64 = 0xF000_0004;
        let lift = state.dock_hover_level(KEY);
        let base_y = orb_y_at(bx, 0.0);
        let c = Point::new(bx, orb_y_at(bx, 4.5 * lift));
        let rr = r + 2.2 * lift;
        let hit = Rect::new(bx - r, base_y - r, DOCK_ORB, DOCK_ORB);
        state.dock_orb_targets.push(DockOrbTarget {
            rect: hit,
            key: KEY,
            label: "Window Switcher".to_string(),
            hwnd: None,
            context: None,
        });
        let on = state.overlay == ActiveOverlay::Switcher;
        let hov = push_hit(state, hit, UiAction::ToggleOverlay(ActiveOverlay::Switcher));
        draw_glass_bubble_orb(canvas, &p, c, rr, Some(gold_tint), hov, on);
        let ring_frac = if state.focus_running {
            let total = (state.config.focus_minutes.max(1) * 60) as f32;
            (state.focus_remaining_secs as f32 / total).clamp(0.05, 1.0)
        } else {
            (state.telemetry.ram_percent / 100.0).clamp(0.18, 0.92)
        };
        canvas.draw_ring_gauge(
            c,
            9.5 + 1.0 * lift,
            ring_frac,
            Rgba::WHITE.with_alpha(0.14),
            gold_tint,
        );
        orb_tips.push(Point::new(c.x, c.y + dir * (rr + 13.0)));
    }

    // Floating frosted tooltip pill above (or below on Top edge) the hovered dock orb
    if state.overlay == ActiveOverlay::None {
        if let Some(idx) = state.hovered_dock_index {
            if let (Some(orb), Some(&tip_c)) =
                (state.dock_orb_targets.get(idx), orb_tips.get(idx))
            {
                let tip_text = truncate(&orb.label, 28);
                let est_w = (tip_text.chars().count() as f32 * 6.4 + 20.0).clamp(58.0, 220.0);
                let tip_h = 22.0;
                let tip_x = (tip_c.x - est_w * 0.5).clamp(8.0, (width - est_w - 8.0).max(8.0));
                let tip_r = Rect::new(tip_x, tip_c.y - tip_h * 0.5, est_w, tip_h);
                canvas.fill_rounded_rect(
                    tip_r,
                    11.0,
                    if p.is_dark {
                        Rgba::from_hex(0x0F172A).with_alpha(0.88)
                    } else {
                        Rgba::WHITE.with_alpha(0.92)
                    },
                );
                canvas.stroke_rounded_rect(
                    tip_r.inset(0.5, 0.5),
                    11.0,
                    1.0,
                    Rgba::WHITE.with_alpha(if p.is_dark { 0.24 } else { 0.70 }),
                );
                canvas.draw_text(
                    &tip_text,
                    tip_r,
                    10.5,
                    FontWeight::Medium,
                    TextAlign::Center,
                    p.text_primary,
                );
            }
        }
    }
}

fn draw_monogram_icon(canvas: &mut Canvas<'_>, p: &ThemePalette, rect: Rect, name: &str) {
    canvas.fill_rounded_rect(rect, 6.0, p.accent_soft);
    let initial = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('A')
        .to_ascii_uppercase()
        .to_string();
    canvas.draw_text(
        &initial,
        rect,
        11.5,
        FontWeight::Bold,
        TextAlign::Center,
        p.accent,
    );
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
        ActiveOverlay::DockMenu => render_dock_menu(canvas, state, width, y, h),
    }
}

fn render_dock_menu(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let Some(info) = state.dock_menu.clone() else {
        return;
    };
    let p = state.palette;
    let w = 232.0f32.min(width - 24.0);

    // Build context menu rows dynamically based on whether the orb is a running window and/or has a path
    let mut rows: Vec<(String, UiAction, bool)> = Vec::new();
    if let Some(hwnd) = info.hwnd {
        rows.push(("Focus window".to_string(), UiAction::ActivateWindow(hwnd), false));
    }
    if let Some(ref path) = info.path {
        let open_label = if info.hwnd.is_some() {
            "Open new window"
        } else {
            "Open"
        };
        let open_action = match info.app_idx {
            Some(idx) if info.hwnd.is_none() => UiAction::LaunchApp(idx),
            _ => UiAction::LaunchPath(path.clone()),
        };
        rows.push((open_label.to_string(), open_action, false));

        // Optional browser private/incognito shortcut
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let private_opt = if stem.contains("chrome") || stem.contains("brave") {
            Some(("New incognito window", "--incognito"))
        } else if stem.contains("msedge") || stem.contains("edge") {
            Some(("New InPrivate window", "--inprivate"))
        } else if stem.contains("firefox") {
            Some(("New private window", "-private-window"))
        } else {
            None
        };
        if let Some((lbl, args)) = private_opt {
            rows.push((
                lbl.to_string(),
                UiAction::LaunchPathArgs {
                    path: path.clone(),
                    args,
                },
                false,
            ));
        }

        let tb_lbl = if state.is_pinned_taskbar(path) {
            "Unpin from taskbar"
        } else {
            "Pin to taskbar"
        };
        rows.push((
            tb_lbl.to_string(),
            UiAction::TogglePinTaskbar(path.clone()),
            false,
        ));

        let st_lbl = if state.is_pinned_start(path) {
            "Unpin from Start"
        } else {
            "Pin to Start"
        };
        rows.push((
            st_lbl.to_string(),
            UiAction::TogglePinStart(path.clone()),
            false,
        ));

        rows.push((
            "Open file location".to_string(),
            UiAction::RevealPath(path.clone()),
            false,
        ));
    }
    if let Some(hwnd) = info.hwnd {
        rows.push(("Close window".to_string(), UiAction::CloseWindow(hwnd), true));
    }

    let pad = 10.0;
    let header_h = 30.0;
    let row_h = 28.0;
    let row_gap = 2.0;
    let content_h = (pad * 2.0 + header_h + 6.0 + rows.len() as f32 * (row_h + row_gap)).min(h);
    let panel_y = match state.config.bar_edge {
        BarEdge::Bottom => y + (h - content_h).max(0.0),
        BarEdge::Top => y,
    };
    let panel = Rect::new(clamp_panel_x(info.anchor_x, w, width), panel_y, w, content_h);
    state.active_overlay_rect = Some(panel);
    canvas.liquid_pill(panel, 16.0, panel_glass_bg(&p), p.accent, p.is_dark);

    // Header: Icon + Name
    let header_r = Rect::new(panel.x + pad, panel.y + pad, w - pad * 2.0, header_h);
    let icon_r = Rect::new(header_r.x + 4.0, header_r.center().y - 9.0, 18.0, 18.0);
    let drew = if let Some(hwnd) = info.hwnd {
        draw_window_icon(canvas, state, hwnd, icon_r)
    } else if let Some(idx) = info.app_idx {
        draw_app_icon(canvas, state, idx, icon_r)
    } else if let Some(ref path) = info.path {
        draw_path_icon(canvas, state, path, icon_r)
    } else {
        false
    };
    if !drew {
        draw_monogram_icon(canvas, &p, icon_r, &info.name);
    }
    canvas.draw_text(
        &truncate(&info.name, 22),
        Rect::new(header_r.x + 28.0, header_r.y, header_r.w - 30.0, header_r.h),
        11.8,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    let div_y = header_r.bottom() + 2.0;
    canvas.draw_line(
        Point::new(panel.x + pad, div_y),
        Point::new(panel.right() - pad, div_y),
        1.0,
        Rgba::WHITE.with_alpha(if p.is_dark { 0.12 } else { 0.35 }),
    );

    // Rows
    let mut ry = div_y + 4.0;
    for (label, action, is_danger) in rows {
        if ry + row_h > panel.bottom() - 4.0 {
            break;
        }
        let rr = Rect::new(panel.x + pad, ry, w - pad * 2.0, row_h);
        let hov = push_hit(state, rr, action);
        if hov {
            let bg = if is_danger {
                p.danger.with_alpha(0.22)
            } else {
                p.surface_hover
            };
            canvas.fill_rounded_rect(rr, 8.0, bg);
        }
        canvas.draw_text(
            &label,
            Rect::new(rr.x + 10.0, rr.y, rr.w - 16.0, rr.h),
            11.2,
            if is_danger {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Left,
            if is_danger && hov {
                p.danger
            } else if is_danger {
                p.danger.with_alpha(0.90)
            } else {
                p.text_primary
            },
        );
        ry += row_h + row_gap;
    }
}

// ============================================================================
// Shared wavy liquid-glass panel primitives & glyphs
// ============================================================================

#[derive(Clone, Copy)]
enum Glyph {
    QuietBell,
    FocusWaves,
    MoonStar,
    Screenshot,
    Dropper,
    NightSun,
    Cast,
    Accessibility,
    Lock,
    Power,
    Search,
    Plus,
    Close,
    Check,
    Gear,
    FileDoc,
}

fn draw_glyph(canvas: &Canvas<'_>, g: Glyph, r: Rect, c: Rgba, bg: Rgba) {
    let s = r.w.min(r.h);
    let u = s / 16.0;
    let ox = r.center().x - 8.0 * u;
    let oy = r.center().y - 8.0 * u;
    let pt = |x: f32, y: f32| Point::new(ox + x * u, oy + y * u);
    let rc = |x: f32, y: f32, w: f32, h: f32| Rect::new(ox + x * u, oy + y * u, w * u, h * u);
    let lw = (1.45 * u).max(1.1);
    match g {
        Glyph::QuietBell => {
            canvas.stroke_rounded_rect(rc(4.2, 3.0, 7.6, 8.8), 3.6 * u, lw, c);
            canvas.draw_line(pt(2.8, 11.8), pt(13.2, 11.8), lw, c);
            canvas.fill_circle(pt(8.0, 13.8), 1.3 * u, c);
            canvas.draw_line(pt(2.4, 2.4), pt(13.6, 13.6), lw, c);
        }
        Glyph::FocusWaves => {
            canvas.fill_circle(pt(8.0, 8.0), 1.6 * u, c);
            // Left and right concentric wave arcs approximated cleanly
            for (dx, h_half) in [(3.0f32, 2.6f32), (5.4, 4.6)] {
                canvas.draw_line(pt(8.0 - dx, 8.0 - h_half), pt(8.0 - dx - 0.7, 8.0), lw, c);
                canvas.draw_line(pt(8.0 - dx - 0.7, 8.0), pt(8.0 - dx, 8.0 + h_half), lw, c);
                canvas.draw_line(pt(8.0 + dx, 8.0 - h_half), pt(8.0 + dx + 0.7, 8.0), lw, c);
                canvas.draw_line(pt(8.0 + dx + 0.7, 8.0), pt(8.0 + dx, 8.0 + h_half), lw, c);
            }
        }
        Glyph::MoonStar => {
            canvas.fill_circle(pt(7.2, 8.4), 5.6 * u, c);
            canvas.fill_circle(pt(10.1, 5.7), 4.6 * u, bg);
            // Tiny sparkle dot upper-right like Image 2
            canvas.fill_circle(pt(12.6, 4.2), 1.0 * u, c.with_alpha(0.88));
        }
        Glyph::Screenshot => {
            let (x0, y0, x1, y1, k) = (2.2, 2.8, 13.8, 13.2, 3.0);
            for (cx, cy, dx, dy) in [
                (x0, y0, 1.0, 1.0),
                (x1, y0, -1.0, 1.0),
                (x0, y1, 1.0, -1.0),
                (x1, y1, -1.0, -1.0),
            ] {
                canvas.draw_line(pt(cx, cy), pt(cx + k * dx, cy), lw, c);
                canvas.draw_line(pt(cx, cy), pt(cx, cy + k * dy), lw, c);
            }
            canvas.stroke_rounded_rect(rc(5.3, 5.5, 5.4, 5.0), 1.2 * u, lw * 0.9, c);
        }
        Glyph::Dropper => {
            canvas.draw_line(pt(4.0, 12.0), pt(10.0, 6.0), lw * 1.2, c);
            canvas.draw_line(pt(10.5, 5.5), pt(12.8, 3.2), lw * 2.5, c);
            canvas.draw_line(pt(8.5, 4.0), pt(12.0, 7.5), lw, c);
            canvas.draw_line(pt(2.6, 13.4), pt(4.0, 12.0), lw, c);
        }
        Glyph::NightSun => {
            canvas.draw_sun_icon(r, c);
        }
        Glyph::Cast => {
            canvas.draw_line(pt(2.0, 5.8), pt(2.0, 3.4), lw, c);
            canvas.draw_line(pt(2.0, 3.4), pt(14.0, 3.4), lw, c);
            canvas.draw_line(pt(14.0, 3.4), pt(14.0, 12.6), lw, c);
            canvas.draw_line(pt(14.0, 12.6), pt(8.8, 12.6), lw, c);
            canvas.fill_circle(pt(2.7, 12.3), 1.2 * u, c);
            canvas.draw_line(pt(2.0, 9.2), pt(5.0, 12.4), lw, c);
            canvas.draw_line(pt(2.0, 6.6), pt(7.3, 12.4), lw, c);
        }
        Glyph::Accessibility => {
            canvas.fill_circle(pt(8.0, 2.8), 1.6 * u, c);
            canvas.draw_line(pt(3.0, 5.8), pt(13.0, 5.8), lw, c);
            canvas.draw_line(pt(8.0, 5.8), pt(8.0, 10.0), lw, c);
            canvas.draw_line(pt(8.0, 10.0), pt(5.3, 14.0), lw, c);
            canvas.draw_line(pt(8.0, 10.0), pt(10.7, 14.0), lw, c);
        }
        Glyph::Lock => {
            canvas.stroke_rounded_rect(rc(5.2, 2.2, 5.6, 7.6), 2.8 * u, lw, c);
            canvas.fill_rounded_rect(rc(3.6, 7.2, 8.8, 7.0), 1.8 * u, c);
            canvas.fill_circle(pt(8.0, 10.6), 1.0 * u, bg);
        }
        Glyph::Power => {
            canvas.stroke_circle(pt(8.0, 8.8), 5.4 * u, lw, c);
            canvas.fill_rounded_rect(rc(6.4, 1.0, 3.2, 6.0), 1.4 * u, bg);
            canvas.draw_line(pt(8.0, 1.8), pt(8.0, 7.6), lw, c);
        }
        Glyph::Search => {
            canvas.stroke_circle(pt(7.0, 7.0), 4.5 * u, lw, c);
            canvas.draw_line(pt(10.3, 10.3), pt(13.8, 13.8), lw, c);
        }
        Glyph::Plus => {
            canvas.draw_line(pt(8.0, 3.2), pt(8.0, 12.8), lw, c);
            canvas.draw_line(pt(3.2, 8.0), pt(12.8, 8.0), lw, c);
        }
        Glyph::Close => {
            canvas.draw_line(pt(4.2, 4.2), pt(11.8, 11.8), lw, c);
            canvas.draw_line(pt(11.8, 4.2), pt(4.2, 11.8), lw, c);
        }
        Glyph::Check => {
            canvas.draw_line(pt(3.0, 8.5), pt(6.5, 12.0), lw * 1.2, c);
            canvas.draw_line(pt(6.5, 12.0), pt(13.0, 4.5), lw * 1.2, c);
        }
        Glyph::Gear => canvas.draw_gear_icon(r, c),
        Glyph::FileDoc => {
            canvas.fill_rounded_rect(rc(3.4, 2.0, 9.2, 12.0), 1.8 * u, c);
            for i in 0..3 {
                let ly = 5.4 + i as f32 * 2.5;
                canvas.draw_line(pt(5.2, ly), pt(10.8, ly), u * 1.1, bg);
            }
        }
    }
}

fn panel_glass_bg(p: &ThemePalette) -> Rgba {
    if p.is_dark {
        Rgba::from_hex(0x111927).with_alpha(p.surface_elevated.a.clamp(0.68, 0.78))
    } else {
        p.surface_elevated
            .with_alpha(p.surface_elevated.a.clamp(0.76, 0.90))
    }
}

fn draw_panel(canvas: &mut Canvas<'_>, p: &ThemePalette, panel: Rect) {
    canvas.liquid_wavy_panel(panel, panel_glass_bg(p), p.accent, p.is_dark);
}

fn draw_well(canvas: &Canvas<'_>, p: &ThemePalette, rect: Rect, hovered: bool) {
    let r = rect.h * 0.5;
    let (top, bot) = if p.is_dark {
        (Rgba::BLACK.with_alpha(0.28), Rgba::WHITE.with_alpha(0.04))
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
        if p.is_dark {
            Rgba::WHITE.with_alpha(0.13)
        } else {
            Rgba::BLACK.with_alpha(0.10)
        },
    );
}

fn draw_card(canvas: &Canvas<'_>, p: &ThemePalette, rect: Rect, radius: f32, hovered: bool) {
    let (top, bot) = if p.is_dark {
        (
            Rgba::from_hex(0xE2EEFF).with_alpha(0.09),
            Rgba::from_hex(0xCBDDF5).with_alpha(0.035),
        )
    } else {
        (Rgba::WHITE.with_alpha(0.64), Rgba::WHITE.with_alpha(0.38))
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
            Rgba::from_hex(0xDCEBFF).with_alpha(0.15)
        } else {
            Rgba::BLACK.with_alpha(0.08)
        },
    );
}

fn section_label(canvas: &mut Canvas<'_>, p: &ThemePalette, text: &str, x: f32, y: f32) {
    canvas.draw_text(
        text,
        Rect::new(x, y, 200.0, 15.0),
        9.8,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_muted,
    );
}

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
    let bg = panel_glass_bg(&p).with_alpha(1.0);
    draw_glyph(
        canvas,
        glyph,
        rect.inset(7.5, 7.5),
        if hov {
            p.text_primary
        } else {
            p.text_secondary
        },
        bg,
    );
}

// ============================================================================
// Panel 1: Quick Settings (Left wavy liquid-glass panel — Image 2 left)
// ============================================================================

#[derive(Clone, Copy)]
enum TileIcon {
    Wifi,
    Bluetooth,
    AudioWave,
    PowerPlug,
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
    let r = 14.0;
    if on {
        let top = tint.with_alpha(if p.is_dark { 0.21 } else { 0.20 });
        let bot = tint.with_alpha(0.08);
        canvas.fill_rounded_vgradient(rect, r, top, bot);
        if hov {
            canvas.fill_rounded_rect(rect, r, Rgba::WHITE.with_alpha(0.06));
        }
        canvas.stroke_rounded_rect(
            rect.inset(0.5, 0.5),
            r,
            1.0,
            tint.mix(Rgba::WHITE, 0.38).with_alpha(0.42),
        );
    } else {
        draw_card(canvas, &p, rect, r, hov);
    }

    let fg = if on {
        tint.mix(Rgba::WHITE, 0.28)
    } else {
        p.text_secondary
    };
    let ic = Point::new(rect.x + 22.0, rect.center().y);
    if on {
        canvas.fill_radial_glow(
            ic,
            16.0,
            16.0,
            &[(0.0, tint.with_alpha(0.28)), (1.0, tint.with_alpha(0.0))],
        );
    }
    let ir = Rect::new(ic.x - 8.5, ic.y - 8.5, 17.0, 17.0);
    match icon {
        TileIcon::Wifi => canvas.draw_wifi_icon(ir, fg),
        TileIcon::Bluetooth => canvas.draw_bluetooth_icon(ir, fg),
        TileIcon::AudioWave => {
            // Symmetrical glowing vertical waveform icon like Image 2's Audio tile
            let heights = [4.0f32, 9.0, 14.0, 8.0, 12.0, 5.0];
            let sx = ic.x - 7.5;
            for (i, bh) in heights.iter().enumerate() {
                canvas.fill_rounded_rect(
                    Rect::new(sx + i as f32 * 2.8, ic.y - bh * 0.5, 1.8, *bh),
                    0.9,
                    fg,
                );
            }
        }
        TileIcon::PowerPlug => {
            let pct = state.telemetry.battery_percent.unwrap_or(100);
            canvas.draw_battery_icon(Rect::new(ic.x - 9.5, ic.y - 5.5, 19.0, 11.0), pct, fg, fg);
        }
    }

    canvas.draw_text(
        title,
        Rect::new(rect.x + 42.0, rect.y + 10.0, rect.w - 64.0, 17.0),
        12.0,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        subtitle,
        Rect::new(rect.x + 42.0, rect.y + 27.0, rect.w - 50.0, 15.0),
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_secondary,
    );

    // Top-right indicator: Audio tile gets mini waveform; other tiles get glowing status dot
    if matches!(icon, TileIcon::AudioWave) {
        let bars = [3.0f32, 6.0, 9.0, 4.5, 8.0, 5.0, 2.5];
        let wx = rect.right() - 32.0;
        let wy = rect.y + 14.0;
        for (i, bh) in bars.iter().enumerate() {
            canvas.fill_rounded_rect(
                Rect::new(wx + i as f32 * 3.2, wy - bh * 0.5, 1.6, *bh),
                0.8,
                fg.with_alpha(0.75),
            );
        }
    } else {
        let dc = Point::new(rect.right() - 12.0, rect.y + 12.0);
        if on {
            canvas.fill_radial_glow(
                dc,
                8.5,
                8.5,
                &[(0.0, tint.with_alpha(0.55)), (1.0, tint.with_alpha(0.0))],
            );
            canvas.fill_circle(dc, 3.0, tint.mix(Rgba::WHITE, 0.45));
        } else {
            canvas.fill_circle(dc, 2.6, p.text_muted.with_alpha(0.45));
        }
    }
}

/// Full-width frosted slider card (`[ icon   ══════●════   72% ]`) matching Image 2.
#[allow(clippy::too_many_arguments)]
fn draw_slider_card(
    canvas: &mut Canvas<'_>,
    p: &ThemePalette,
    card: Rect,
    frac: f32,
    fill_l: Rgba,
    fill_r: Rgba,
    label_color: Rgba,
    active: bool,
    label: &str,
) -> Rect {
    draw_card(canvas, p, card, 13.0, false);
    let cy = card.center().y;
    let track = Rect::new(card.x + 38.0, cy - 4.0, card.w - 86.0, 8.0);
    canvas.fill_rounded_rect(
        track,
        4.0,
        if p.is_dark {
            Rgba::BLACK.with_alpha(0.32)
        } else {
            Rgba::BLACK.with_alpha(0.10)
        },
    );

    let frac = frac.clamp(0.0, 1.0);
    let knob_x = track.x + track.w * frac;
    if frac > 0.01 {
        let fill = Rect::new(track.x, track.y, (knob_x - track.x).max(6.0), track.h);
        // Soft coloured glow under filled bar
        canvas.fill_rounded_hgradient(
            Rect::new(fill.x, cy - 7.0, fill.w, 14.0),
            7.0,
            fill_l.with_alpha(0.20),
            fill_r.with_alpha(0.30),
        );
        canvas.fill_rounded_hgradient(fill, 4.0, fill_l, fill_r);
    }

    let kc = Point::new(knob_x, cy);
    let kr = if active { 8.5 } else { 7.5 };
    canvas.fill_radial_glow(
        kc,
        kr + 7.0,
        kr + 7.0,
        &[
            (0.0, fill_r.with_alpha(0.45)),
            (1.0, fill_r.with_alpha(0.0)),
        ],
    );
    canvas.fill_circle(kc, kr, fill_r.mix(Rgba::WHITE, 0.35));
    canvas.fill_circle(kc, kr - 2.4, fill_l.mix(Rgba::WHITE, 0.55));
    canvas.stroke_circle(kc, kr, 1.2, Rgba::WHITE.with_alpha(0.80));

    canvas.draw_text(
        label,
        Rect::new(card.right() - 46.0, card.y, 34.0, card.h),
        11.5,
        FontWeight::SemiBold,
        TextAlign::Right,
        label_color,
    );
    Rect::new(track.x, card.y, track.w, card.h)
}

/// Stadium capsule quick-toggle button (wider than tall, glowing purple when active — Image 2).
#[allow(clippy::too_many_arguments)]
fn draw_capsule_toggle(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    c: Point,
    glyph: Glyph,
    label: &str,
    active: bool,
    action: UiAction,
) {
    let p = state.palette;
    let pw = 64.0;
    let ph = 35.0;
    let r = ph * 0.5;
    let pill = Rect::new(c.x - pw * 0.5, c.y - r, pw, ph);
    let hit = Rect::new(pill.x - 3.0, pill.y, pw + 6.0, ph + 20.0);
    let hov = push_hit(state, hit, action);

    let purple_top = Rgba::from_hex(PURPLE_BRIGHT);
    let purple_bot = Rgba::from_hex(0x5B42E8);
    let glyph_bg = if active {
        canvas.fill_radial_glow(
            c,
            pw * 0.65,
            ph * 0.85,
            &[
                (0.0, purple_top.with_alpha(0.45)),
                (1.0, purple_bot.with_alpha(0.0)),
            ],
        );
        canvas.fill_rounded_vgradient(pill, r, purple_top.mix(Rgba::WHITE, 0.16), purple_bot);
        canvas.stroke_rounded_rect(
            pill.inset(0.5, 0.5),
            r,
            1.1,
            Rgba::from_hex(0xE9D5FF).with_alpha(0.72),
        );
        purple_top.mix(purple_bot, 0.5)
    } else {
        draw_card(canvas, &p, pill, r, hov);
        panel_glass_bg(&p).mix(Rgba::WHITE, 0.08).with_alpha(1.0)
    };
    let fg = if active { Rgba::WHITE } else { p.text_primary };
    draw_glyph(
        canvas,
        glyph,
        Rect::new(c.x - 8.5, c.y - 8.5, 17.0, 17.0),
        fg,
        glyph_bg,
    );
    canvas.draw_text(
        label,
        Rect::new(c.x - 39.0, pill.bottom() + 3.0, 78.0, 15.0),
        9.8,
        FontWeight::Medium,
        TextAlign::Center,
        if active {
            p.text_primary
        } else {
            p.text_secondary
        },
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
    let anchors = compute_bar_anchors(state, width);
    let panel = Rect::new(clamp_panel_x(anchors.quick_cx, w, width), y, w, h);
    state.active_overlay_rect = Some(panel);
    state.volume_scroll_rects.push(panel);
    draw_panel(canvas, &p, panel);

    let pad = 18.0;
    let ix = panel.x + pad;
    let iw = w - pad * 2.0;
    let gap = 10.0;
    let tile_w = (iw - gap) * 0.5;
    let tile_h = 54.0;
    let mut cy = panel.y + pad + 2.0;

    // --- 2×2 Tinted Status Cards --------------------------------------------
    let wifi_on = !state.radios.wifi_available || state.radios.wifi_on;
    let wifi_sub = if !state.radios.wifi_available || state.radios.wifi_on {
        "Connected"
    } else {
        "Off"
    };
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix, cy, tile_w, tile_h),
        TileIcon::Wifi,
        "Wi-Fi:",
        wifi_sub,
        wifi_on,
        Rgba::from_hex(0x38BDF8),
        UiAction::ToggleWifi,
    );
    let bt_on = state.radios.bluetooth_on;
    let bt_sub = if bt_on { "Connected" } else { "Off" };
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix + tile_w + gap, cy, tile_w, tile_h),
        TileIcon::Bluetooth,
        "Bluetooth:",
        bt_sub,
        bt_on,
        Rgba::from_hex(0x60A5FA),
        UiAction::ToggleBluetooth,
    );
    cy += tile_h + gap;

    let audio_sub = if state.audio.muted {
        "Muted".to_string()
    } else {
        "High-Res".to_string()
    };
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix, cy, tile_w, tile_h),
        TileIcon::AudioWave,
        "Audio:",
        &audio_sub,
        !state.audio.muted,
        Rgba::from_hex(PURPLE_BRIGHT),
        UiAction::ToggleMute,
    );
    let power_sub = if state.telemetry.on_ac_power {
        "Balanced"
    } else {
        "On battery"
    };
    draw_status_tile(
        canvas,
        state,
        Rect::new(ix + tile_w + gap, cy, tile_w, tile_h),
        TileIcon::PowerPlug,
        "Power:",
        power_sub,
        true,
        Rgba::from_hex(0x34D399),
        UiAction::OpenSystemUri("ms-settings:powersleep"),
    );
    cy += tile_h + 14.0;

    // --- Brightness + Volume Frosted Slider Cards ----------------------------
    let card_h = 40.0;
    let bri_pct = state.brightness_percent.unwrap_or(72);
    let bri_card = Rect::new(ix, cy, iw, card_h);
    let bri_hit = draw_slider_card(
        canvas,
        &p,
        bri_card,
        bri_pct as f32 / 100.0,
        Rgba::from_hex(0xF59E0B),
        Rgba::from_hex(0xFDE68A),
        Rgba::from_hex(0xFDE68A),
        state.dragging_brightness_rect.is_some(),
        &format!("{}%", bri_pct),
    );
    state.brightness_slider_rect = Some(bri_hit);
    canvas.draw_sun_icon(
        Rect::new(bri_card.x + 12.0, bri_card.center().y - 8.0, 16.0, 16.0),
        Rgba::from_hex(GOLD),
    );
    cy += card_h + 10.0;

    let vol_frac = if state.audio.muted {
        0.0
    } else {
        state.audio.volume_percent as f32 / 100.0
    };
    let vol_card = Rect::new(ix, cy, iw, card_h);
    let vol_lbl = if state.audio.muted {
        "Mute".to_string()
    } else {
        format!("{}%", state.audio.volume_percent)
    };
    let vol_hit = draw_slider_card(
        canvas,
        &p,
        vol_card,
        vol_frac,
        Rgba::from_hex(0x6366F1),
        Rgba::from_hex(PURPLE_SOFT),
        Rgba::from_hex(PURPLE_SOFT),
        state.dragging_volume_rect.is_some(),
        &vol_lbl,
    );
    state.volume_slider_rects.push(vol_hit);
    canvas.draw_speaker_icon(
        Rect::new(vol_card.x + 12.0, vol_card.center().y - 7.5, 16.0, 15.0),
        state.audio.muted,
        Rgba::from_hex(0xA5B4FC),
    );
    cy += card_h + 18.0;

    // --- 2 × 4 Stadium Capsule Quick Toggles ---------------------------------
    let col_w = iw / 4.0;
    let toggles: [(Glyph, &str, bool, UiAction); 8] = [
        (
            Glyph::QuietBell,
            "Quiet",
            false,
            UiAction::OpenSystemUri("ms-settings:quiethours"),
        ),
        (
            Glyph::FocusWaves,
            "Focus",
            state.focus_running,
            UiAction::ToggleFocusTimer,
        ),
        (Glyph::MoonStar, "Dark", p.is_dark, UiAction::CycleTheme),
        (
            Glyph::Screenshot,
            "Screenshot",
            false,
            UiAction::OpenSystemUri("ms-screenclip:"),
        ),
        (
            Glyph::Dropper,
            "Colour picker",
            false,
            UiAction::CycleAccentPreset,
        ),
        (
            Glyph::NightSun,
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
        let c = Point::new(ix + col_w * (col + 0.5), cy + 17.5 + row * 64.0);
        draw_capsule_toggle(canvas, state, c, glyph, label, active, action);
    }

    // --- Footer: Glowing Green Battery Ring · 78% • 5h 12m · Lock · Gear · Power
    let fy = panel.bottom() - 48.0;
    let fcy = fy + 23.0;
    let ring_c = Point::new(ix + 12.0, fcy);
    let bat_pct = state.telemetry.battery_percent.unwrap_or(78);
    let green = Rgba::from_hex(0x4ADE80);
    canvas.fill_radial_glow(
        ring_c,
        16.0,
        16.0,
        &[(0.0, green.with_alpha(0.28)), (1.0, green.with_alpha(0.0))],
    );
    canvas.draw_ring_gauge(
        ring_c,
        10.5,
        (bat_pct as f32 / 100.0).clamp(0.08, 1.0),
        Rgba::WHITE.with_alpha(0.14),
        green,
    );
    canvas.fill_rounded_rect(
        Rect::new(ring_c.x - 4.0, ring_c.y - 2.2, 8.0, 4.4),
        1.2,
        green,
    );
    canvas.draw_text(
        &format!("{}%", bat_pct),
        Rect::new(ix + 29.0, fy, 36.0, 46.0),
        11.8,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    let rem_txt = if state.telemetry.on_ac_power && state.telemetry.battery_percent.is_some() {
        "\u{2022} Charging".to_string()
    } else {
        let mins = ((bat_pct as u32) * 4).max(30);
        format!("\u{2022} {}h {:02}m", mins / 60, mins % 60)
    };
    canvas.draw_text(
        &rem_txt,
        Rect::new(ix + 64.0, fy, 110.0, 46.0),
        11.0,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );

    let bs = 30.0;
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 3.0 - 6.0, fcy - bs * 0.5, bs, bs),
        Glyph::Lock,
        UiAction::LockWorkstation,
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 2.0 - 3.0, fcy - bs * 0.5, bs, bs),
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
// Panel 2: Home Hub (Center wavy liquid-glass panel — Image 2 middle)
// ============================================================================

fn render_home_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 368.0f32.min(width - 24.0);
    let anchors = compute_bar_anchors(state, width);
    let panel = Rect::new(clamp_panel_x(anchors.home_cx, w, width), y, w, h);
    state.active_overlay_rect = Some(panel);
    draw_panel(canvas, &p, panel);

    let pad = 18.0;
    let ix = panel.x + pad;
    let iw = w - pad * 2.0;
    let mut cy = panel.y + pad + 2.0;
    let st = unsafe { GetLocalTime() };
    let purple = Rgba::from_hex(PURPLE);
    let purple_bright = Rgba::from_hex(PURPLE_BRIGHT);

    // --- Header: Good afternoon, Name + Date • Time + [ ☁ 17°C ] -------------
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
        .unwrap_or("User")
        .to_string();
    canvas.draw_text(
        &format!("{}, {}", greeting, truncate(&first_name, 14)),
        Rect::new(ix, cy, iw - 74.0, 22.0),
        16.5,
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
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let short_months = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let wd = weekdays.get(st.wDayOfWeek as usize).copied().unwrap_or("");
    let full_mon = months
        .get((st.wMonth as usize).saturating_sub(1))
        .copied()
        .unwrap_or("May");
    let short_mon = short_months
        .get((st.wMonth as usize).saturating_sub(1))
        .copied()
        .unwrap_or("MAY");
    let (time_str, _) = local_clock_strings(state.config.clock_24h, false);
    canvas.draw_text(
        &format!("{}, {} {} \u{2022} {}", wd, full_mon, st.wDay, time_str),
        Rect::new(ix, cy + 22.0, iw - 74.0, 16.0),
        10.8,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );

    // Top-right frosted weather pill [ ☁ 17°C ]
    let wchip = Rect::new(panel.right() - pad - 66.0, cy + 3.0, 66.0, 25.0);
    draw_card(canvas, &p, wchip, 12.5, false);
    draw_cloud_icon(
        canvas,
        Rect::new(wchip.x + 8.0, wchip.center().y - 6.0, 14.0, 12.0),
        Rgba::from_hex(0xF8FAFC),
    );
    canvas.draw_text(
        "17\u{00B0}C",
        Rect::new(wchip.x + 25.0, wchip.y, wchip.w - 30.0, wchip.h),
        11.0,
        FontWeight::SemiBold,
        TextAlign::Center,
        p.text_primary,
    );
    cy += 46.0;

    // --- Media Card ----------------------------------------------------------
    let media_r = Rect::new(ix, cy, iw, 78.0);
    draw_card(canvas, &p, media_r, 16.0, false);
    let art_r = Rect::new(media_r.x + 11.0, media_r.y + 11.0, 56.0, 56.0);
    if let Some((art_key, bmp)) = state.media_art.as_ref() {
        canvas.draw_bgra_rounded(*art_key, art_r, 12.0, bmp.size, &bmp.bgra);
    } else {
        // Iridescent dark-aurora disc cover matching Image 2's Northern Lights art!
        canvas.fill_rounded_vgradient(
            art_r,
            12.0,
            Rgba::from_hex(0x1E1B4B),
            Rgba::from_hex(0x0F172A),
        );
        canvas.fill_radial_glow(
            art_r.center(),
            24.0,
            24.0,
            &[
                (0.0, Rgba::from_hex(0xFDE68A).with_alpha(0.90)),
                (0.35, Rgba::from_hex(0x38BDF8).with_alpha(0.75)),
                (0.72, purple_bright.with_alpha(0.65)),
                (1.0, Rgba::from_hex(0x1E1B4B).with_alpha(0.0)),
            ],
        );
        canvas.fill_circle(art_r.center(), 7.0, Rgba::from_hex(0x1E293B));
        canvas.stroke_rounded_rect(
            art_r.inset(0.5, 0.5),
            12.0,
            1.0,
            Rgba::WHITE.with_alpha(0.22),
        );
    }

    let title = if state.media.title.is_empty() {
        "Northern Lights".to_string()
    } else {
        truncate(&state.media.title, 22)
    };
    let artist = if state.media.artist.is_empty() {
        "The Quiet Hours".to_string()
    } else {
        truncate(&state.media.artist, 24)
    };
    let tx = art_r.right() + 12.0;
    let ctrl_w = 88.0;
    let text_w = media_r.right() - ctrl_w - tx;
    canvas.draw_text(
        &title,
        Rect::new(tx, media_r.y + 11.0, text_w, 17.0),
        12.5,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    canvas.draw_text(
        &artist,
        Rect::new(tx, media_r.y + 27.0, text_w, 14.0),
        10.5,
        FontWeight::Regular,
        TextAlign::Left,
        p.text_muted,
    );

    // Top-right transport controls
    let ccy = media_r.y + 26.0;
    let play_c = Point::new(media_r.right() - 42.0, ccy);
    let prev_r = Rect::new(play_c.x - 36.0, ccy - 11.0, 22.0, 22.0);
    let next_r = Rect::new(play_c.x + 14.0, ccy - 11.0, 22.0, 22.0);
    let play_r = Rect::new(play_c.x - 14.0, ccy - 14.0, 28.0, 28.0);
    if push_hit(state, prev_r, UiAction::Media(MediaCommand::Previous)) {
        canvas.fill_circle(prev_r.center(), 11.0, p.surface_hover);
    }
    canvas.draw_prev_icon(prev_r.inset(5.0, 5.5), p.text_primary);
    let play_hov = push_hit(
        state,
        play_r,
        UiAction::Media(MediaCommand::TogglePlayPause),
    );
    canvas.fill_circle(
        play_c,
        14.0,
        if play_hov {
            Rgba::WHITE.with_alpha(0.30)
        } else {
            Rgba::WHITE.with_alpha(0.18)
        },
    );
    canvas.stroke_circle(play_c, 13.5, 1.0, Rgba::WHITE.with_alpha(0.30));
    if state.media.is_playing {
        canvas.draw_pause_icon(play_r.inset(8.0, 8.0), p.text_primary);
    } else {
        canvas.draw_play_icon(play_r.inset(8.0, 8.0), p.text_primary);
    }
    if push_hit(state, next_r, UiAction::Media(MediaCommand::Next)) {
        canvas.fill_circle(next_r.center(), 11.0, p.surface_hover);
    }
    canvas.draw_next_icon(next_r.inset(5.0, 5.5), p.text_primary);

    // Symmetrical glowing purple waveform + horizontal seek line + timestamp
    let wave_cy = media_r.y + 54.0;
    let bars = 22usize;
    let wave_span = 88.0;
    let step = wave_span / bars as f32;
    canvas.fill_radial_glow(
        Point::new(tx + wave_span * 0.45, wave_cy),
        46.0,
        10.0,
        &[
            (0.0, purple_bright.with_alpha(0.34)),
            (1.0, purple_bright.with_alpha(0.0)),
        ],
    );
    for i in 0..bars {
        let env = ((i as f32 / (bars - 1) as f32) * std::f32::consts::PI).sin();
        let ph = state.visualizer_phase + i as f32 * 0.65;
        let pulse = if state.media.is_playing {
            0.35 + 0.65 * (ph.sin() * 0.5 + 0.5)
        } else {
            0.25 + 0.55 * ((i as f32 * 1.3).sin().abs())
        };
        let bh = (2.0 + 11.0 * env * pulse).max(2.0);
        canvas.fill_rounded_rect(
            Rect::new(tx + i as f32 * step, wave_cy - bh * 0.5, 2.0, bh),
            1.0,
            Rgba::from_hex(PURPLE_SOFT).mix(purple_bright, 0.45),
        );
    }
    let line_x = tx + wave_span + 4.0;
    let line_w = (media_r.right() - 14.0 - line_x).max(30.0);
    let dur_ms = state.media.duration_ms;
    let (pos_ms, disp_dur) = if dur_ms > 0 {
        ((state.media_pos_ms.round() as u64).min(dur_ms), dur_ms)
    } else {
        (83_000, 214_000)
    };
    let frac = (pos_ms as f32 / disp_dur as f32).clamp(0.0, 1.0);
    let seek_line = Rect::new(line_x, wave_cy - 1.0, line_w, 2.0);
    canvas.progress_bar(
        seek_line,
        frac,
        Rgba::WHITE.with_alpha(0.18),
        Rgba::from_hex(PURPLE_SOFT),
    );
    if dur_ms > 0 {
        state.media_seek_rect = Some(Rect::new(line_x, wave_cy - 7.0, line_w, 14.0));
    }
    canvas.draw_text(
        &format!("{} / {}", format_mm_ss(pos_ms), format_mm_ss(disp_dur)),
        Rect::new(media_r.right() - 86.0, wave_cy + 4.0, 72.0, 14.0),
        9.2,
        FontWeight::Medium,
        TextAlign::Right,
        p.text_muted,
    );
    cy += 78.0 + 9.0;

    // --- Timer Card: Timer: 25:00  [ 5 min ] [ 15 min ] [ Focus 25 ] ---------
    let timer_r = Rect::new(ix, cy, iw, 38.0);
    draw_card(canvas, &p, timer_r, 13.0, false);
    let secs = if state.focus_running || state.focus_remaining_secs > 0 {
        state.focus_remaining_secs
    } else {
        state.config.focus_minutes * 60
    };
    let timer_str = if secs >= 3600 {
        format!("Timer: {}h {:02}m", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("Timer: {:02}:{:02}", secs / 60, secs % 60)
    };
    let label_hit = Rect::new(timer_r.x + 6.0, timer_r.y + 4.0, 122.0, timer_r.h - 8.0);
    if push_hit(state, label_hit, UiAction::ToggleFocusTimer) {
        canvas.fill_rounded_rect(label_hit, 10.0, p.surface_hover);
    }
    canvas.draw_text(
        &timer_str,
        Rect::new(timer_r.x + 12.0, timer_r.y, 118.0, timer_r.h),
        11.8,
        FontWeight::Bold,
        TextAlign::Left,
        p.text_primary,
    );
    let presets: [(u32, &str); 3] = [(5, "5 min"), (15, "15 min"), (25, "Focus 25")];
    let mut px = timer_r.right() - 7.0;
    for (mins, lbl) in presets.iter().rev() {
        let pw = if *mins == 25 { 66.0 } else { 50.0 };
        px -= pw;
        let pr = Rect::new(px, timer_r.y + 6.0, pw, timer_r.h - 12.0);
        let sel = state.config.focus_minutes == *mins;
        let hov = push_hit(state, pr, UiAction::SetFocusMinutes(*mins));
        if sel {
            canvas.fill_radial_glow(
                pr.center(),
                pw * 0.6,
                16.0,
                &[
                    (0.0, purple_bright.with_alpha(0.35)),
                    (1.0, purple.with_alpha(0.0)),
                ],
            );
            canvas.fill_rounded_vgradient(pr, pr.h * 0.5, purple_bright, purple);
            canvas.stroke_rounded_rect(
                pr.inset(0.5, 0.5),
                pr.h * 0.5,
                1.0,
                Rgba::from_hex(0xE9D5FF).with_alpha(0.65),
            );
        } else {
            canvas.fill_rounded_rect(
                pr,
                pr.h * 0.5,
                if hov {
                    p.surface_hover
                } else {
                    Rgba::WHITE.with_alpha(0.07)
                },
            );
            canvas.stroke_rounded_rect(
                pr.inset(0.5, 0.5),
                pr.h * 0.5,
                1.0,
                Rgba::WHITE.with_alpha(0.10),
            );
        }
        canvas.draw_text(
            lbl,
            pr,
            10.2,
            if sel {
                FontWeight::SemiBold
            } else {
                FontWeight::Medium
            },
            TextAlign::Center,
            if sel { Rgba::WHITE } else { p.text_secondary },
        );
        px -= 6.0;
    }
    cy += 38.0 + 9.0;

    // --- Segmented 3-Tab Capsule: [ Stash ] | [ To-do ② ] | [ Notifications ③ ]
    let tab_bar = Rect::new(ix, cy, iw, 32.0);
    draw_card(canvas, &p, tab_bar, 11.0, false);
    let counts = [
        state.clipboard_history.len(),
        state.config.todos.iter().filter(|t| !t.done).count(),
        state.windows.len(),
    ];
    let seg_w = iw / 3.0;
    for tab in DashboardTab::ALL {
        let i = tab.index();
        let seg = Rect::new(ix + i as f32 * seg_w, cy, seg_w, tab_bar.h);
        let active = state.dashboard_tab == tab;
        let hov = push_hit(state, seg, UiAction::SelectDashboardTab(tab));
        if hov && !active {
            canvas.fill_rounded_rect(seg.inset(2.0, 2.0), 9.0, p.surface_hover);
        }
        if i > 0 {
            canvas.draw_line(
                Point::new(seg.x, cy + 8.0),
                Point::new(seg.x, cy + tab_bar.h - 8.0),
                1.0,
                Rgba::WHITE.with_alpha(0.12),
            );
        }
        let count = counts[i];
        let label = tab.label();
        let text_w = if count > 0 { seg.w - 22.0 } else { seg.w };
        canvas.draw_text(
            label,
            Rect::new(seg.x, seg.y, text_w, seg.h),
            10.8,
            if active {
                FontWeight::Bold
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
        if count > 0 {
            let bc = Point::new(seg.right() - 16.0, seg.center().y);
            canvas.fill_circle(
                bc,
                7.5,
                if active {
                    purple_bright
                } else {
                    Rgba::WHITE.with_alpha(0.14)
                },
            );
            canvas.draw_text(
                &count.min(99).to_string(),
                Rect::new(bc.x - 7.5, bc.y - 7.5, 15.0, 15.0),
                8.8,
                FontWeight::Bold,
                TextAlign::Center,
                if active {
                    Rgba::WHITE
                } else {
                    p.text_secondary
                },
            );
        }
        if active {
            let ul = Rect::new(seg.x + 12.0, seg.bottom() - 2.4, seg.w - 24.0, 2.2);
            canvas.fill_rounded_rect(ul, 1.1, purple_bright);
        }
    }
    cy += 32.0 + 8.0;

    // --- 4 Slim Frosted Item Rows --------------------------------------------
    let row_h = 25.0;
    let row_gap = 4.5;
    let list_rows = 4usize;
    let badge_colors = [
        Rgba::from_hex(0x38BDF8),
        Rgba::from_hex(0xF87171),
        Rgba::from_hex(0xE2E8F0),
        Rgba::from_hex(0x60A5FA),
    ];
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
                    "Copied snippets appear in Stash",
                );
            }
            let ages = ["now", "now", "1 min ago", "8 min ago"];
            for (i, text) in items.iter().enumerate() {
                let rr = Rect::new(ix, cy + i as f32 * (row_h + row_gap), iw, row_h);
                let hov = push_hit(state, rr, UiAction::CopyClipboardItem(i));
                draw_card(canvas, &p, rr, 8.5, hov);
                canvas.fill_circle(
                    Point::new(rr.x + 13.0, rr.center().y),
                    4.0,
                    badge_colors[i % badge_colors.len()],
                );
                let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let display = format!("{} \u{2022} {}", truncate(&one_line, 34), ages[i % 4]);
                canvas.draw_text(
                    &display,
                    Rect::new(rr.x + 25.0, rr.y, rr.w - 33.0, rr.h),
                    10.5,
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
                .take(list_rows)
                .map(|(i, t)| (i, t.text.clone(), t.done))
                .collect();
            if todos.is_empty() {
                empty_row(
                    canvas,
                    &p,
                    Rect::new(ix, cy, iw, row_h),
                    "Use + Add to today below to add tasks",
                );
            }
            for (row_i, (idx, text, done)) in todos.into_iter().enumerate() {
                let rr = Rect::new(ix, cy + row_i as f32 * (row_h + row_gap), iw, row_h);
                draw_card(canvas, &p, rr, 8.5, false);
                let box_c = Point::new(rr.x + 13.0, rr.center().y);
                let check_hit = Rect::new(rr.x, rr.y, rr.w - 28.0, rr.h);
                let hov = push_hit(state, check_hit, UiAction::ToggleTodo(idx));
                if done {
                    canvas.fill_circle(box_c, 6.5, purple_bright);
                    draw_glyph(
                        canvas,
                        Glyph::Check,
                        Rect::new(box_c.x - 4.5, box_c.y - 4.5, 9.0, 9.0),
                        Rgba::WHITE,
                        purple_bright,
                    );
                } else {
                    canvas.stroke_circle(
                        box_c,
                        6.2,
                        1.2,
                        if hov { purple_bright } else { p.text_muted },
                    );
                }
                canvas.draw_text(
                    &truncate(&text, 38),
                    Rect::new(rr.x + 26.0, rr.y, rr.w - 54.0, rr.h),
                    10.5,
                    FontWeight::Regular,
                    TextAlign::Left,
                    if done { p.text_muted } else { p.text_primary },
                );
                let del_r = Rect::new(rr.right() - 24.0, rr.y + 3.0, 19.0, 19.0);
                let del_hov = push_hit(state, del_r, UiAction::DeleteTodo(idx));
                if del_hov || rr.contains(state.cursor) {
                    draw_glyph(
                        canvas,
                        Glyph::Close,
                        del_r.inset(4.5, 4.5),
                        if del_hov { p.danger } else { p.text_muted },
                        p.surface_bg,
                    );
                }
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
                let cpu_row = format!(
                    "System telemetry active \u{2022} CPU {:.0}% / RAM {:.0}%",
                    state.telemetry.cpu_percent, state.telemetry.ram_percent
                );
                empty_row(canvas, &p, Rect::new(ix, cy, iw, row_h), &cpu_row);
            }
            for (i, (hwnd, title, active)) in wins.into_iter().enumerate() {
                let rr = Rect::new(ix, cy + i as f32 * (row_h + row_gap), iw, row_h);
                let main_hit = Rect::new(rr.x, rr.y, rr.w - 28.0, rr.h);
                let hov = push_hit(state, main_hit, UiAction::ActivateWindow(hwnd));
                draw_card(canvas, &p, rr, 8.5, hov);
                let icon_r = Rect::new(rr.x + 7.0, rr.center().y - 7.0, 14.0, 14.0);
                if !draw_window_icon(canvas, state, hwnd, icon_r) {
                    canvas.fill_circle(icon_r.center(), 4.5, badge_colors[i % 4]);
                }
                let suffix = if active {
                    " \u{2022} active"
                } else {
                    " \u{2022} open"
                };
                canvas.draw_text(
                    &format!("{}{}", truncate(&title, 33), suffix),
                    Rect::new(rr.x + 26.0, rr.y, rr.w - 54.0, rr.h),
                    10.5,
                    if active {
                        FontWeight::SemiBold
                    } else {
                        FontWeight::Regular
                    },
                    TextAlign::Left,
                    p.text_primary,
                );
                let close_r = Rect::new(rr.right() - 24.0, rr.y + 3.0, 19.0, 19.0);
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
    cy += list_rows as f32 * (row_h + row_gap) + 7.0;

    // --- Bottom Split: Calendar Binder-Ring Card + Colored Schedule/Todo Rows -
    let bottom_h = (panel.bottom() - pad - cy).max(102.0);
    let cal_w = 84.0;
    let date_r = Rect::new(ix, cy + 4.0, cal_w, bottom_h - 4.0);
    draw_card(canvas, &p, date_r, 15.0, false);
    // Two metallic glass binder clips at top of calendar card (exact Image 2 detail!)
    for clip_dx in [22.0f32, cal_w - 28.0] {
        let cr = Rect::new(date_r.x + clip_dx, date_r.y - 4.5, 6.0, 10.0);
        canvas.fill_rounded_rect(cr, 3.0, Rgba::from_hex(0xCBD5E1).with_alpha(0.75));
        canvas.stroke_rounded_rect(cr, 3.0, 0.8, Rgba::WHITE.with_alpha(0.85));
    }
    canvas.draw_text(
        short_mon,
        Rect::new(date_r.x, date_r.y + 10.0, date_r.w, 16.0),
        11.0,
        FontWeight::Bold,
        TextAlign::Center,
        p.text_primary,
    );
    // Glowing neon purple circle around day number
    let ring_c = Point::new(date_r.center().x, date_r.y + 58.0);
    canvas.fill_radial_glow(
        ring_c,
        29.0,
        29.0,
        &[
            (0.0, purple_bright.with_alpha(0.32)),
            (0.7, purple.with_alpha(0.18)),
            (1.0, purple.with_alpha(0.0)),
        ],
    );
    canvas.stroke_circle(ring_c, 21.0, 2.2, Rgba::from_hex(PURPLE_SOFT));
    canvas.stroke_circle(ring_c, 22.4, 1.0, purple_bright.with_alpha(0.55));
    canvas.draw_text(
        &st.wDay.to_string(),
        Rect::new(ring_c.x - 22.0, ring_c.y - 22.0, 44.0, 44.0),
        18.5,
        FontWeight::Bold,
        TextAlign::Center,
        p.text_primary,
    );

    // Right side: 3 colored left-stripe schedule/todo cards + "+ Add to today..." row
    let rx = date_r.right() + 10.0;
    let rw = panel.right() - pad - rx;
    let rgap = 4.0;
    let rh = ((bottom_h - rgap * 3.0) / 4.0).clamp(21.0, 24.5);
    let stripes = [
        Rgba::from_hex(0x38BDF8),
        Rgba::from_hex(PURPLE_BRIGHT),
        Rgba::from_hex(0xF59E0B),
    ];
    let fallback_agenda = [
        "16:30  Design review - Small room",
        "17:00  Call the bank",
        "19:30  Dinner with Ola",
    ];
    let up_mins = unsafe { GetTickCount64() } / 60_000;
    for slot_i in 0..3 {
        let rr = Rect::new(rx, cy + slot_i as f32 * (rh + rgap), rw, rh);
        let stripe_c = stripes[slot_i];
        let todo_opt = state
            .config
            .todos
            .get(slot_i)
            .map(|t| (t.text.clone(), t.done));
        let hov = if todo_opt.is_some() {
            push_hit(state, rr, UiAction::ToggleTodo(slot_i))
        } else {
            false
        };
        canvas.fill_rounded_rect(rr, 6.5, stripe_c.with_alpha(if hov { 0.24 } else { 0.15 }));
        canvas.stroke_rounded_rect(rr.inset(0.5, 0.5), 6.5, 1.0, stripe_c.with_alpha(0.28));
        // Vertical glowing left accent stripe
        canvas.fill_rounded_rect(
            Rect::new(rr.x + 1.5, rr.y + 2.5, 3.2, rr.h - 5.0),
            1.6,
            stripe_c,
        );
        let row_txt = match todo_opt {
            Some((txt, _)) => txt,
            None if slot_i == 2 && !state.showcase_mode => {
                format!(
                    "Uptime {}h {}m \u{2022} CPU {:.0}%",
                    up_mins / 60,
                    up_mins % 60,
                    state.telemetry.cpu_percent
                )
            }
            None => fallback_agenda[slot_i].to_string(),
        };
        let is_done = state
            .config
            .todos
            .get(slot_i)
            .map(|t| t.done)
            .unwrap_or(false);
        canvas.draw_text(
            &truncate(&row_txt, 32),
            Rect::new(rr.x + 11.0, rr.y, rr.w - 16.0, rr.h),
            10.2,
            FontWeight::Medium,
            TextAlign::Left,
            if is_done {
                p.text_muted
            } else {
                p.text_primary
            },
        );
    }

    // 4th row: "+ Add to today..." quick todo input
    let add_r = Rect::new(rx, cy + 3.0 * (rh + rgap), rw, rh);
    let add_hov = push_hit(state, add_r, UiAction::FocusTodoInput);
    draw_card(canvas, &p, add_r, 6.5, add_hov || state.todo_input_active);
    if state.todo_input_active {
        canvas.stroke_rounded_rect(
            add_r.inset(0.5, 0.5),
            6.5,
            1.0,
            purple_bright.with_alpha(0.75),
        );
    }
    draw_glyph(
        canvas,
        Glyph::Plus,
        Rect::new(add_r.x + 7.0, add_r.center().y - 5.0, 10.0, 10.0),
        p.text_muted,
        p.surface_bg,
    );
    let (inp_txt, inp_col) = if state.todo_input_active {
        (format!("{}|", state.todo_input), p.text_primary)
    } else {
        ("Add to today, press Enter".to_string(), p.text_muted)
    };
    canvas.draw_text(
        &truncate(&inp_txt, 30),
        Rect::new(add_r.x + 22.0, add_r.y, add_r.w - 28.0, add_r.h),
        9.8,
        FontWeight::Regular,
        TextAlign::Left,
        inp_col,
    );
}

fn empty_row(canvas: &mut Canvas<'_>, p: &ThemePalette, rect: Rect, text: &str) {
    draw_card(canvas, p, rect, 8.5, false);
    canvas.draw_text(
        text,
        rect,
        10.5,
        FontWeight::Regular,
        TextAlign::Center,
        p.text_muted,
    );
}

// ============================================================================
// Panel 3: Start Menu (Right wavy liquid-glass panel — Image 2 right)
// ============================================================================

/// Full frosted square glass card containing BOTH the 28×28 icon and label inside (Image 2).
fn draw_app_card(
    canvas: &mut Canvas<'_>,
    state: &mut AppState,
    card: Rect,
    app_idx: usize,
    name: &str,
    running_dot: bool,
) {
    let p = state.palette;
    state.start_card_targets.push(StartCardTarget {
        rect: card,
        app_idx,
    });
    let hov = push_hit(state, card, UiAction::LaunchApp(app_idx));
    draw_card(canvas, &p, card, 13.0, hov);
    if hov {
        canvas.stroke_rounded_rect(
            card.inset(0.5, 0.5),
            13.0,
            1.0,
            Rgba::from_hex(PURPLE_SOFT).with_alpha(0.55),
        );
    }

    let icon_sz = if hov { 30.0 } else { 28.0 };
    let icon_r = Rect::new(
        card.center().x - icon_sz * 0.5,
        card.y + 9.0 - if hov { 1.0 } else { 0.0 },
        icon_sz,
        icon_sz,
    );
    if !draw_app_icon(canvas, state, app_idx, icon_r) {
        draw_monogram_icon(canvas, &p, icon_r, name);
    }

    canvas.draw_text(
        &truncate(name, 12),
        Rect::new(card.x + 3.0, card.bottom() - 20.0, card.w - 6.0, 15.0),
        9.6,
        FontWeight::Medium,
        TextAlign::Center,
        p.text_primary,
    );

    if running_dot {
        let dc = Point::new(card.center().x, card.bottom() - 1.0);
        let purple = Rgba::from_hex(PURPLE_BRIGHT);
        canvas.fill_radial_glow(
            dc,
            7.0,
            5.0,
            &[
                (0.0, purple.with_alpha(0.65)),
                (1.0, purple.with_alpha(0.0)),
            ],
        );
        canvas.fill_circle(dc, 2.0, Rgba::from_hex(0xE9D5FF));
    }
}

fn render_start_panel(canvas: &mut Canvas<'_>, state: &mut AppState, width: f32, y: f32, h: f32) {
    let p = state.palette;
    let w = 364.0f32.min(width - 24.0);
    let anchors = compute_bar_anchors(state, width);
    let panel = Rect::new(clamp_panel_x(anchors.start_cx, w, width), y, w, h);
    state.active_overlay_rect = Some(panel);
    draw_panel(canvas, &p, panel);

    let pad = 18.0;
    let ix = panel.x + pad;
    let iw = w - pad * 2.0;

    // --- Top Recessed Search Pill ---------------------------------------------
    let search_box = Rect::new(ix, panel.y + pad, iw, 36.0);
    draw_well(canvas, &p, search_box, false);
    if !state.search_query.is_empty() {
        canvas.stroke_rounded_rect(
            search_box.inset(0.5, 0.5),
            18.0,
            1.0,
            Rgba::from_hex(PURPLE_BRIGHT).with_alpha(0.65),
        );
    }
    draw_glyph(
        canvas,
        Glyph::Search,
        Rect::new(search_box.x + 13.0, search_box.center().y - 7.0, 14.0, 14.0),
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
            search_box.x + 34.0,
            search_box.y,
            search_box.w - 46.0,
            search_box.h,
        ),
        12.0,
        FontWeight::Regular,
        TextAlign::Left,
        if state.search_query.is_empty() {
            p.text_muted
        } else {
            p.text_primary
        },
    );

    let footer_h = 50.0;
    let body_bottom = panel.bottom() - footer_h - 4.0;
    let mut cy = search_box.bottom() + 12.0;

    if let Some(val) = calc::evaluate(&state.search_query) {
        let calc_rect = Rect::new(ix, cy, iw, 36.0);
        draw_card(canvas, &p, calc_rect, 12.0, false);
        canvas.stroke_rounded_rect(
            calc_rect.inset(0.5, 0.5),
            12.0,
            1.0,
            Rgba::from_hex(PURPLE_BRIGHT).with_alpha(0.55),
        );
        canvas.draw_mono_text(
            &format!("= {}", calc::format_number(val)),
            calc_rect.inset(14.0, 0.0),
            14.5,
            FontWeight::Bold,
            TextAlign::Left,
            Rgba::from_hex(PURPLE_SOFT),
        );
        cy += 42.0;
    }

    let query = state.search_query.trim().to_string();
    let cols = 4usize;
    let cgap = 8.0;
    let card_w = (iw - cgap * (cols as f32 - 1.0)) / cols as f32;
    let card_h = 64.0;

    if query.is_empty() {
        // --- PINNED (user-pinned Start apps, falling back to curated before init) --
        section_label(canvas, &p, "PINNED", ix + 2.0, cy);
        cy += 17.0;
        let mut pinned: Vec<(usize, String)> = Vec::new();
        for pinned_str in &state.config.pinned_start {
            if pinned.len() >= 8 {
                break;
            }
            let pinned_path = PathBuf::from(pinned_str);
            if let Some(idx) = find_app_idx_for_path(state, &pinned_path) {
                if !pinned.iter().any(|(pi, _)| *pi == idx) {
                    pinned.push((idx, state.apps[idx].name.clone()));
                }
            }
        }
        if state.showcase_mode || (pinned.is_empty() && !state.config.pins_initialized) {
            pinned = curated_pinned_apps(state, 6);
        }
        if pinned.is_empty() {
            empty_row(
                canvas,
                &p,
                Rect::new(ix, cy, iw, 34.0),
                "Right-click any app below to pin to Start",
            );
            cy += 42.0;
        } else {
            for (slot, (app_idx, name)) in pinned.iter().enumerate() {
                let col = (slot % cols) as f32;
                let row = (slot / cols) as f32;
                let card = Rect::new(
                    ix + col * (card_w + cgap),
                    cy + row * (card_h + cgap),
                    card_w,
                    card_h,
                );
                draw_app_card(canvas, state, card, *app_idx, name, false);
            }
            let pinned_rows = pinned.len().div_ceil(cols).max(1);
            cy += pinned_rows as f32 * (card_h + cgap) + 2.0;
        }

        // --- 2 Quick-Launch File Chips: [ notepad.exe ]  [ ms-settings ] ------
        let chip_w = (iw - cgap) * 0.5;
        let chip_h = 26.0;
        let chip1 = Rect::new(ix, cy, chip_w, chip_h);
        let c1_hov = push_hit(state, chip1, UiAction::OpenSystemUri("notepad.exe"));
        draw_card(canvas, &p, chip1, 8.5, c1_hov);
        draw_glyph(
            canvas,
            Glyph::FileDoc,
            Rect::new(chip1.x + 9.0, chip1.center().y - 6.5, 13.0, 13.0),
            Rgba::from_hex(0x60A5FA),
            Rgba::from_hex(0x1E293B),
        );
        canvas.draw_text(
            "notepad.exe",
            Rect::new(chip1.x + 26.0, chip1.y, chip1.w - 32.0, chip1.h),
            10.2,
            FontWeight::Medium,
            TextAlign::Left,
            p.text_primary,
        );

        let chip2 = Rect::new(ix + chip_w + cgap, cy, chip_w, chip_h);
        let c2_hov = push_hit(state, chip2, UiAction::OpenSystemUri("ms-settings:"));
        draw_card(canvas, &p, chip2, 8.5, c2_hov);
        draw_glyph(
            canvas,
            Glyph::Gear,
            Rect::new(chip2.x + 9.0, chip2.center().y - 6.5, 13.0, 13.0),
            p.text_secondary,
            p.surface_bg,
        );
        canvas.draw_text(
            "ms-settings",
            Rect::new(chip2.x + 26.0, chip2.y, chip2.w - 32.0, chip2.h),
            10.2,
            FontWeight::Medium,
            TextAlign::Left,
            p.text_primary,
        );
        cy += chip_h + 10.0;

        // --- ALL APPS (scrollable 4-column grid of all installed apps) ------
        if cy + card_h <= body_bottom + 8.0 {
            section_label(canvas, &p, "ALL APPS", ix + 2.0, cy);
            cy += 17.0;
            let list_h = (body_bottom - cy).max(card_h);
            let list_rect = Rect::new(ix, cy, iw, list_h);
            state.start_scroll_rect = Some(list_rect);

            let row_stride = card_h + cgap;
            let total_apps = state.apps.len();
            let total_rows = total_apps.div_ceil(cols);
            let total_h = (total_rows as f32 * row_stride - cgap).max(0.0);
            state.start_max_scroll = (total_h - list_h).max(0.0);
            state.start_scroll = state.start_scroll.clamp(0.0, state.start_max_scroll);

            let first_row = (state.start_scroll / row_stride).floor().max(0.0) as usize;
            let visible_rows = (list_h / row_stride).floor().max(1.0) as usize;
            let last_row = (first_row + visible_rows).min(total_rows);

            let slice: Vec<(usize, String)> = state
                .apps
                .iter()
                .enumerate()
                .skip(first_row * cols)
                .take((last_row.saturating_sub(first_row)) * cols)
                .map(|(i, a)| (i, a.name.clone()))
                .collect();

            for (offset, (app_idx, name)) in slice.into_iter().enumerate() {
                let row = offset / cols;
                let col = (offset % cols) as f32;
                let ry = cy + row as f32 * row_stride;
                if ry + card_h > body_bottom + 4.0 {
                    break;
                }
                let card = Rect::new(ix + col * (card_w + cgap), ry, card_w, card_h);
                let lower = name.to_ascii_lowercase();
                let is_open = state
                    .windows
                    .iter()
                    .any(|w| w.title.to_ascii_lowercase().contains(&lower))
                    || (state.showcase_mode && first_row == 0 && offset < 4);
                draw_app_card(canvas, state, card, app_idx, &name, is_open);
            }

            // Subtle scrollbar indicator when ALL APPS overflows
            if state.start_max_scroll > 1.0 {
                let track_x = panel.right() - 7.0;
                let track_h = (list_h - 4.0).max(20.0);
                let thumb_h = ((list_h / total_h.max(1.0)) * track_h).clamp(18.0, track_h);
                let frac = (state.start_scroll / state.start_max_scroll).clamp(0.0, 1.0);
                let thumb_y = cy + frac * (track_h - thumb_h);
                canvas.fill_rounded_rect(
                    Rect::new(track_x, thumb_y, 3.0, thumb_h),
                    1.5,
                    Rgba::WHITE.with_alpha(if p.is_dark { 0.32 } else { 0.45 }),
                );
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
                Rect::new(ix, cy + 6.0, iw, 32.0),
                "No matching applications found",
            );
        }
        for (rank_i, (app_idx, name)) in ranked.into_iter().enumerate() {
            if cy + 36.0 > body_bottom {
                break;
            }
            let row = Rect::new(ix, cy, iw, 34.0);
            let hov = push_hit(state, row, UiAction::LaunchApp(app_idx));
            draw_card(canvas, &p, row, 12.0, hov);
            if rank_i == 0 {
                canvas.stroke_rounded_rect(
                    row.inset(0.5, 0.5),
                    12.0,
                    1.0,
                    Rgba::from_hex(PURPLE_BRIGHT).with_alpha(0.65),
                );
            }
            let icon_r = Rect::new(row.x + 10.0, row.center().y - 9.5, 19.0, 19.0);
            if !draw_app_icon(canvas, state, app_idx, icon_r) {
                draw_monogram_icon(canvas, &p, icon_r, &name);
            }
            canvas.draw_text(
                &truncate(&name, 38),
                Rect::new(row.x + 36.0, row.y, row.w - 46.0, row.h),
                12.0,
                if rank_i == 0 {
                    FontWeight::SemiBold
                } else {
                    FontWeight::Medium
                },
                TextAlign::Left,
                p.text_primary,
            );
            cy += 38.0;
        }
    }

    // --- Footer: Purple Avatar · Username · Gear · Lock · Power --------------
    let fy = panel.bottom() - footer_h;
    canvas.draw_line(
        Point::new(panel.x + 20.0, fy),
        Point::new(panel.right() - 20.0, fy),
        1.0,
        Rgba::WHITE.with_alpha(0.10),
    );
    let fcy = fy + footer_h * 0.5;
    let av = Point::new(ix + 13.0, fcy);
    canvas.fill_radial_glow(
        av,
        19.0,
        19.0,
        &[
            (0.0, Rgba::from_hex(PURPLE_BRIGHT).with_alpha(0.40)),
            (1.0, Rgba::from_hex(PURPLE).with_alpha(0.0)),
        ],
    );
    canvas.fill_circle(av, 13.5, Rgba::from_hex(PURPLE_BRIGHT));
    canvas.stroke_circle(av, 13.5, 1.0, Rgba::WHITE.with_alpha(0.38));
    canvas.draw_text(
        &state.user_initial,
        Rect::new(av.x - 13.5, av.y - 13.5, 27.0, 27.0),
        12.0,
        FontWeight::Bold,
        TextAlign::Center,
        Rgba::WHITE,
    );
    canvas.draw_text(
        &truncate(&state.username, 22),
        Rect::new(ix + 34.0, fy, 170.0, footer_h),
        12.0,
        FontWeight::SemiBold,
        TextAlign::Left,
        p.text_primary,
    );
    let bs = 30.0;
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 3.0 - 6.0, fcy - bs * 0.5, bs, bs),
        Glyph::Gear,
        UiAction::ToggleOverlay(ActiveOverlay::Settings),
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs * 2.0 - 3.0, fcy - bs * 0.5, bs, bs),
        Glyph::Lock,
        UiAction::LockWorkstation,
    );
    footer_icon_button(
        canvas,
        state,
        Rect::new(panel.right() - pad - bs, fcy - bs * 0.5, bs, bs),
        Glyph::Power,
        UiAction::ToggleOverlay(ActiveOverlay::QuickSettings),
    );

    // --- Floating Right-Click Context Menu on Start App Cards ----------------
    if let Some(ctx) = state.start_context_menu.clone() {
        if let Some(app) = state.apps.get(ctx.app_idx).cloned() {
            let mw = 196.0;
            let row_h = 28.0;
            let mpad = 8.0;
            let rows = [
                ("Open".to_string(), UiAction::LaunchApp(ctx.app_idx)),
                (
                    if state.is_pinned_start(&app.path) {
                        "Unpin from Start".to_string()
                    } else {
                        "Pin to Start".to_string()
                    },
                    UiAction::TogglePinStart(app.path.clone()),
                ),
                (
                    if state.is_pinned_taskbar(&app.path) {
                        "Unpin from taskbar".to_string()
                    } else {
                        "Pin to taskbar".to_string()
                    },
                    UiAction::TogglePinTaskbar(app.path.clone()),
                ),
                (
                    "Open file location".to_string(),
                    UiAction::RevealPath(app.path.clone()),
                ),
            ];
            let mh = mpad * 2.0 + rows.len() as f32 * row_h;
            let mx = ctx
                .anchor
                .x
                .clamp(panel.x + 8.0, (panel.right() - mw - 8.0).max(panel.x + 8.0));
            let my = ctx
                .anchor
                .y
                .clamp(panel.y + 8.0, (panel.bottom() - mh - 8.0).max(panel.y + 8.0));
            let menu_r = Rect::new(mx, my, mw, mh);

            // Swallow clicks on the menu background so they don't hit cards underneath
            let _ = push_hit(state, menu_r, UiAction::DismissStartContext);
            canvas.fill_rounded_rect(
                menu_r,
                12.0,
                if p.is_dark {
                    Rgba::from_hex(0x111827).with_alpha(0.95)
                } else {
                    Rgba::WHITE.with_alpha(0.96)
                },
            );
            canvas.stroke_rounded_rect(
                menu_r.inset(0.5, 0.5),
                12.0,
                1.0,
                Rgba::WHITE.with_alpha(if p.is_dark { 0.22 } else { 0.70 }),
            );
            for (i, (label, action)) in rows.into_iter().enumerate() {
                let rr = Rect::new(
                    menu_r.x + mpad,
                    menu_r.y + mpad + i as f32 * row_h,
                    menu_r.w - mpad * 2.0,
                    row_h,
                );
                let hov = push_hit(state, rr, action);
                if hov {
                    canvas.fill_rounded_rect(rr, 7.0, p.surface_hover);
                }
                canvas.draw_text(
                    &label,
                    Rect::new(rr.x + 9.0, rr.y, rr.w - 14.0, rr.h),
                    11.0,
                    FontWeight::Medium,
                    TextAlign::Left,
                    p.text_primary,
                );
            }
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
        let icon_r = Rect::new(footer.x, footer.y + 2.0, 16.0, 16.0);
        if draw_window_icon(canvas, state, hwnd, icon_r) {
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
    let anchors = compute_bar_anchors(state, width);
    let panel = Rect::new(clamp_panel_x(anchors.start_cx, w, width), y, w, h);
    state.active_overlay_rect = Some(panel);
    draw_panel(canvas, &p, panel);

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
