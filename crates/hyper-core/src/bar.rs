//! Pure-Rust centered floating-island bar layout and hit-testing.

use crate::{config::Settings, state::ShellState};
use hyper_shapes::{Point, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandKind {
    Apps,
    Pill,
    Stats,
    Clock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandRect {
    pub kind: IslandKind,
    pub rect: Rect,
    pub corner_radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarHit {
    App(usize),
    Pill,
    Stats,
    Clock,
    Empty,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarLayout {
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub islands: Vec<IslandRect>,
    pub app_slots: Vec<Rect>,
    /// Expanded home panel rect anchored to the pill when `pill_expand > 0.01`.
    pub expanded_panel: Option<Rect>,
}

impl BarLayout {
    /// Compute centered floating glass islands for a given viewport width and shell state.
    pub fn compute(viewport_width: f32, settings: &Settings, state: &ShellState) -> Self {
        let bar_height = settings.bar.height.max(36.0);
        let gap = settings.bar.island_gap.max(4.0);
        let radius = settings.bar.corner_radius.min(bar_height * 0.5);
        let expand = state.pill_expand_progress().clamp(0.0, 1.0);

        // Leave room above (or below) the bar inside the overlay canvas for the
        // morphing home panel and drop shadows.
        let panel_max_height = 176.0_f32;
        let shadow_pad = 16.0_f32;
        let canvas_height = bar_height + panel_max_height + shadow_pad * 2.0;
        let bar_y = match settings.bar.position {
            crate::config::BarPosition::Bottom => canvas_height - shadow_pad - bar_height,
            crate::config::BarPosition::Top => shadow_pad,
        };

        let mut specs: Vec<(IslandKind, f32)> = Vec::with_capacity(4);

        if settings.islands.show_apps {
            let count = state.apps.len().clamp(1, 10) as f32;
            let slot_width = 34.0_f32;
            let slot_gap = 6.0_f32;
            let apps_width = 20.0 + count * slot_width + (count - 1.0).max(0.0) * slot_gap;
            specs.push((IslandKind::Apps, apps_width));
        }

        if settings.islands.show_pill {
            let collapsed_w = 186.0_f32;
            let expanded_w = 248.0_f32;
            let pill_w = collapsed_w + (expanded_w - collapsed_w) * expand;
            specs.push((IslandKind::Pill, pill_w));
        }

        if settings.islands.show_stats {
            specs.push((IslandKind::Stats, 134.0));
        }

        if settings.islands.show_clock {
            specs.push((IslandKind::Clock, 118.0));
        }

        let total_width: f32 = specs.iter().map(|(_, w)| *w).sum::<f32>()
            + gap * (specs.len().saturating_sub(1) as f32);

        let start_x = ((viewport_width - total_width) * 0.5).max(shadow_pad);
        let mut cursor_x = start_x;
        let mut islands = Vec::with_capacity(specs.len());
        let mut app_slots = Vec::new();
        let mut pill_rect = None;

        for (kind, width) in specs {
            let rect = Rect::new(cursor_x, bar_y, width, bar_height);
            let island_radius = if kind == IslandKind::Pill {
                bar_height * 0.5
            } else {
                radius
            };

            if kind == IslandKind::Apps {
                let slot_size = 32.0_f32;
                let slot_gap = 6.0_f32;
                let mut sx = rect.x + 10.0;
                let sy = rect.y + (rect.height - slot_size) * 0.5;
                for _ in 0..state.apps.len().min(10) {
                    app_slots.push(Rect::new(sx, sy, slot_size, slot_size));
                    sx += slot_size + slot_gap;
                }
            }

            if kind == IslandKind::Pill {
                pill_rect = Some(rect);
            }

            islands.push(IslandRect {
                kind,
                rect,
                corner_radius: island_radius,
            });
            cursor_x += width + gap;
        }

        let expanded_panel = if expand > 0.02 {
            pill_rect.map(|pill| {
                let panel_w = 340.0_f32 * (0.75 + 0.25 * expand);
                let panel_h = (panel_max_height - 12.0) * expand;
                let px = (pill.center().x - panel_w * 0.5)
                    .clamp(shadow_pad, (viewport_width - panel_w - shadow_pad).max(shadow_pad));
                let py = match settings.bar.position {
                    crate::config::BarPosition::Bottom => bar_y - 10.0 - panel_h,
                    crate::config::BarPosition::Top => bar_y + bar_height + 10.0,
                };
                Rect::new(px, py, panel_w, panel_h)
            })
        } else {
            None
        };

        Self {
            canvas_width: viewport_width,
            canvas_height,
            islands,
            app_slots,
            expanded_panel,
        }
    }

    pub fn hit_test(&self, point: Point) -> BarHit {
        if let Some(panel) = self.expanded_panel {
            if panel.contains(point) {
                return BarHit::Pill;
            }
        }

        for (index, slot) in self.app_slots.iter().enumerate() {
            if slot.contains(point) {
                return BarHit::App(index);
            }
        }

        for island in &self.islands {
            if island.rect.contains(point) {
                return match island.kind {
                    IslandKind::Apps => BarHit::Empty,
                    IslandKind::Pill => BarHit::Pill,
                    IslandKind::Stats => BarHit::Stats,
                    IslandKind::Clock => BarHit::Clock,
                };
            }
        }

        BarHit::Empty
    }

    /// True if `point` lies on any interactive glass island or open panel.
    pub fn is_interactive_point(&self, point: Point) -> bool {
        if let Some(panel) = self.expanded_panel {
            if panel.contains(point) {
                return true;
            }
        }
        self.islands.iter().any(|i| i.rect.contains(point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppEntry;

    #[test]
    fn islands_are_horizontally_centered_with_gaps() {
        let settings = Settings::default();
        let mut state = ShellState::new(&settings);
        state.apps = vec![
            AppEntry::new(1, "Terminal", true),
            AppEntry::new(2, "Browser", false),
        ];

        let layout = BarLayout::compute(1920.0, &settings, &state);
        assert_eq!(layout.islands.len(), 4);

        let left = layout.islands.first().unwrap().rect.x;
        let right = layout.islands.last().unwrap().rect.right();
        let center = (left + right) * 0.5;
        assert!((center - 960.0).abs() < 1.0);
    }

    #[test]
    fn hit_test_identifies_app_slot_and_empty_gaps() {
        let settings = Settings::default();
        let mut state = ShellState::new(&settings);
        state.apps = vec![AppEntry::new(1, "Code", true)];

        let layout = BarLayout::compute(1280.0, &settings, &state);
        let slot_center = layout.app_slots[0].center();
        assert_eq!(layout.hit_test(slot_center), BarHit::App(0));

        // Gap between island 0 and island 1 should not be interactive.
        let gap_x = layout.islands[0].rect.right() + settings.bar.island_gap * 0.5;
        let gap_y = layout.islands[0].rect.center().y;
        assert!(!layout.is_interactive_point(Point::new(gap_x, gap_y)));
    }
}
