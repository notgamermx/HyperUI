//! Renders the complete Smooth-inspired floating bar and morphing pill scene.

use crate::canvas::GlassCanvas;
use hyper_core::{BarHit, BarLayout, IslandKind, ShellState};
use hyper_shapes::{GlassPalette, Rect, Rgba};

pub fn render_bar_scene(
    canvas: &mut GlassCanvas,
    layout: &BarLayout,
    state: &ShellState,
    palette: &GlassPalette,
) {
    canvas.clear();

    // 1. Draw expanded Home Panel behind/above the pill if animating or open.
    if let Some(panel_rect) = layout.expanded_panel {
        let expand = state.pill_expand_progress().clamp(0.0, 1.0);
        let panel_palette = GlassPalette {
            surface: palette.surface.with_alpha(palette.surface.a * expand),
            surface_elevated: palette
                .surface_elevated
                .with_alpha(palette.surface_elevated.a * expand),
            rim: palette.rim.with_alpha(palette.rim.a * expand),
            shadow: palette.shadow.with_alpha(palette.shadow.a * expand),
            ..*palette
        };
        canvas.draw_glass_surface(panel_rect, 20.0, &panel_palette, true);

        if expand > 0.55 {
            let content_alpha = ((expand - 0.55) / 0.45).clamp(0.0, 1.0);
            draw_home_panel_contents(canvas, panel_rect, state, palette, content_alpha);
        }
    }

    // 2. Draw each floating glass island.
    for island in &layout.islands {
        let is_hovered = match (island.kind, state.hovered) {
            (IslandKind::Pill, BarHit::Pill)
            | (IslandKind::Stats, BarHit::Stats)
            | (IslandKind::Clock, BarHit::Clock) => true,
            (IslandKind::Apps, BarHit::App(_)) => true,
            _ => false,
        };

        canvas.draw_glass_surface(island.rect, island.corner_radius, palette, is_hovered);

        match island.kind {
            IslandKind::Apps => draw_apps_island(canvas, layout, state, palette),
            IslandKind::Pill => draw_pill_island(canvas, island.rect, state, palette),
            IslandKind::Stats => draw_stats_island(canvas, island.rect, state, palette),
            IslandKind::Clock => draw_clock_island(canvas, island.rect, state, palette),
        }
    }
}

fn draw_apps_island(
    canvas: &mut GlassCanvas,
    layout: &BarLayout,
    state: &ShellState,
    palette: &GlassPalette,
) {
    for (idx, slot) in layout.app_slots.iter().enumerate() {
        let Some(app) = state.apps.get(idx) else {
            continue;
        };
        let hovered = state.hovered == BarHit::App(idx);
        let chip_fill = if app.wants_attention {
            palette.attention.with_alpha(0.35)
        } else if app.is_active || hovered {
            palette.accent.with_alpha(if hovered { 0.36 } else { 0.24 })
        } else {
            palette.chip_fill
        };

        canvas.fill_rounded_rect(*slot, 10.0, chip_fill);

        let badge = app.monogram();
        let text_w = GlassCanvas::measure_text(&badge, 1);
        let tx = slot.x + (slot.width - text_w) * 0.5;
        let ty = slot.y + (slot.height - 7.0) * 0.5;
        canvas.draw_text(&badge, tx, ty, 1, palette.text_primary);

        // Active / attention indicator dot beneath the icon chip.
        if app.is_active || app.wants_attention {
            let dot_w = if app.is_active { 12.0 } else { 6.0 };
            let dot = Rect::new(slot.center().x - dot_w * 0.5, slot.bottom() + 2.0, dot_w, 2.5);
            let dot_color = if app.wants_attention {
                palette.attention
            } else {
                palette.accent
            };
            canvas.fill_rounded_rect(dot, 1.25, dot_color);
        }
    }
}

fn draw_pill_island(
    canvas: &mut GlassCanvas,
    rect: Rect,
    state: &ShellState,
    palette: &GlassPalette,
) {
    // Live accent dot on the left side of the pill.
    let dot_size = 8.0;
    let dot_rect = Rect::new(
        rect.x + 14.0,
        rect.center().y - dot_size * 0.5,
        dot_size,
        dot_size,
    );
    canvas.fill_rounded_rect(dot_rect, 4.0, palette.accent);

    // Active app title or HyperUI status label.
    let label = state
        .apps
        .iter()
        .find(|a| a.is_active)
        .map(|a| a.title.as_str())
        .unwrap_or("HYPERUI");
    let short_label = truncate_ascii(label, 16);
    canvas.draw_text(
        &short_label,
        rect.x + 28.0,
        rect.center().y - 3.5,
        1,
        palette.text_primary,
    );

    // Subtle right-side pill indicator showing expand/collapse state.
    let mode_tag = if state.pill_expand_progress() > 0.5 {
        "HOME"
    } else if state.try_mode {
        "TRY"
    } else {
        "SHELL"
    };
    let tag_w = GlassCanvas::measure_text(mode_tag, 1);
    canvas.draw_text(
        mode_tag,
        rect.right() - tag_w - 14.0,
        rect.center().y - 3.5,
        1,
        palette.text_secondary,
    );
}

fn draw_stats_island(
    canvas: &mut GlassCanvas,
    rect: Rect,
    state: &ShellState,
    palette: &GlassPalette,
) {
    let cpu_label = format!("CPU {:>2}%", state.stats.cpu_percent);
    let ram_label = format!("RAM {:>2}%", state.stats.memory_percent);

    let left_x = rect.x + 12.0;
    let top_y = rect.y + 10.0;
    let bot_y = rect.y + 25.0;

    canvas.draw_text(&cpu_label, left_x, top_y, 1, palette.text_primary);
    canvas.draw_text(&ram_label, left_x, bot_y, 1, palette.text_secondary);

    // Mini usage bars on the right half of the island.
    let bar_x = rect.x + 68.0;
    let bar_w = (rect.right() - bar_x - 12.0).max(20.0);

    draw_meter(
        canvas,
        Rect::new(bar_x, top_y + 1.0, bar_w, 5.0),
        f32::from(state.stats.cpu_percent) / 100.0,
        palette.chip_fill,
        palette.accent,
    );
    draw_meter(
        canvas,
        Rect::new(bar_x, bot_y + 1.0, bar_w, 5.0),
        f32::from(state.stats.memory_percent) / 100.0,
        palette.chip_fill,
        palette.text_secondary,
    );
}

fn draw_clock_island(
    canvas: &mut GlassCanvas,
    rect: Rect,
    state: &ShellState,
    palette: &GlassPalette,
) {
    let time_w = GlassCanvas::measure_text(&state.time_label, 2);
    let tx = rect.x + (rect.width - time_w) * 0.5;
    canvas.draw_text(&state.time_label, tx, rect.y + 9.0, 2, palette.text_primary);

    let date_w = GlassCanvas::measure_text(&state.date_label, 1);
    let dx = rect.x + (rect.width - date_w) * 0.5;
    canvas.draw_text(&state.date_label, dx, rect.y + 29.0, 1, palette.text_secondary);
}

fn draw_home_panel_contents(
    canvas: &mut GlassCanvas,
    rect: Rect,
    state: &ShellState,
    palette: &GlassPalette,
    alpha: f32,
) {
    let primary = palette.text_primary.with_alpha(palette.text_primary.a * alpha);
    let secondary = palette
        .text_secondary
        .with_alpha(palette.text_secondary.a * alpha);
    let accent = palette.accent.with_alpha(palette.accent.a * alpha);
    let track = palette.chip_fill.with_alpha(palette.chip_fill.a * alpha);

    let pad = 16.0;
    canvas.draw_text("HYPERUI HOME", rect.x + pad, rect.y + pad, 2, primary);

    let subtitle = if state.try_mode {
        "TRY MODE - TASKBAR UNTOUCHED"
    } else {
        "FLOATING GLASS SHELL"
    };
    canvas.draw_text(subtitle, rect.x + pad, rect.y + pad + 20.0, 1, secondary);

    let apps_line = format!("WINDOWS: {}", state.apps.len());
    canvas.draw_text(&apps_line, rect.x + pad, rect.y + pad + 42.0, 1, primary);

    let cpu_line = format!("PROCESSOR: {}%", state.stats.cpu_percent);
    canvas.draw_text(&cpu_line, rect.x + pad, rect.y + pad + 62.0, 1, secondary);
    draw_meter(
        canvas,
        Rect::new(rect.x + pad, rect.y + pad + 74.0, rect.width - pad * 2.0, 6.0),
        f32::from(state.stats.cpu_percent) / 100.0,
        track,
        accent,
    );

    let ram_line = format!(
        "MEMORY: {:.1} / {:.1} GB ({}%)",
        state.stats.memory_used_gb, state.stats.memory_total_gb, state.stats.memory_percent
    );
    canvas.draw_text(&ram_line, rect.x + pad, rect.y + pad + 92.0, 1, secondary);
    draw_meter(
        canvas,
        Rect::new(rect.x + pad, rect.y + pad + 104.0, rect.width - pad * 2.0, 6.0),
        f32::from(state.stats.memory_percent) / 100.0,
        track,
        primary,
    );

    canvas.draw_text(
        "CLICK PILL TO COLLAPSE - RIGHT CLICK TO EXIT",
        rect.x + pad,
        rect.bottom() - 18.0,
        1,
        secondary,
    );
}

fn draw_meter(canvas: &mut GlassCanvas, rect: Rect, ratio: f32, track: Rgba, fill: Rgba) {
    let r = rect.height * 0.5;
    canvas.fill_rounded_rect(rect, r, track);
    let clamped = ratio.clamp(0.0, 1.0);
    if clamped > 0.01 {
        let filled = Rect::new(rect.x, rect.y, (rect.width * clamped).max(rect.height), rect.height);
        canvas.fill_rounded_rect(filled, r, fill);
    }
}

fn truncate_ascii(input: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for ch in input.chars().take(max_chars) {
        if ch.is_ascii() {
            out.push(ch);
        }
    }
    if out.trim().is_empty() {
        "APP".to_owned()
    } else {
        out
    }
}
