//! The first run: three short questions and nothing else.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Edge, Glass, Hide, Surface, Theme};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const SIZE: (f32, f32) = (540.0, 470.0);

pub fn draw(ui: &mut Ui, step: u8) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(34.0, 28.0);
    let mut foot = a.cut_bottom(40.0);
    for i in 0..3u8 {
        let on = i == step;
        ui.p.fill(rect(foot.x + i as f32 * 14.0 + if i > step { 14.0 } else { 0.0 }, foot.cy() - 3.5, if on { 21.0 } else { 7.0 }, 7.0), 3.5, if on { c.accent } else { c.track });
    }
    let next = foot.cut_right(140.0);
    match step {
        0 => {
            mark(ui, rect(a.x, a.y, 44.0, 44.0));
            a.cut_top(60.0);
            ui.text(&format!("{} {}", tr("This is"), smooth_core::APP), a.cut_top(36.0), 26.0, 600, c.text);
            a.cut_top(6.0);
            let h = ui.para(tr("A Caelestia-inspired floating shell for Windows 11 with tonal modular pills, a dynamic center hub, and an optional live Glassy mode."), a, 14.0, c.dim);
            a.cut_top(h + 22.0);
            for (gl, t) in [
                (g::BRUSH, tr("Pick Caelestia tonal surfaces or frosted Glassy mode")),
                (g::HIDE, tr("Auto-hide the bar and Windows taskbar in the background")),
                (g::KEYBOARD, tr("The Windows key opens Start and search")),
                (g::RESTART, tr("Quit at any time and your Windows taskbar comes back")),
            ] {
                let mut r = a.cut_top(30.0);
                ui.p.icon(gl, r.cut_left(20.0), 15.0, c.accent);
                r.cut_left(12.0);
                ui.text(t, r, 13.5, 400, c.text);
            }
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(1)));
        }
        1 => {
            head(ui, &mut a, tr("How should it look?"), tr("You can change all of this later in settings."));
            ui.text(tr("Surface style"), a.cut_top(24.0), 12.5, 600, c.dim);
            let s = st.cfg.look.surface;
            ui.segments(
                a.cut_top(40.0),
                &[
                    (tr("Caelestia (tonal)").into(), s == Surface::Caelestia, Act::Set(Rc::new(|c| c.look.surface = Surface::Caelestia))),
                    (
                        tr("Glassy (live blur)").into(),
                        s == Surface::Glassy,
                        Act::Set(Rc::new(|c| {
                            c.look.surface = Surface::Glassy;
                            c.look.glass = Glass::Live;
                        })),
                    ),
                ],
            );
            a.cut_top(14.0);
            ui.text(tr("Theme"), a.cut_top(24.0), 12.5, 600, c.dim);
            let t = st.cfg.look.theme;
            let set = |t: Theme| Act::Set(Rc::new(move |c| c.look.theme = t));
            ui.segments(
                a.cut_top(40.0),
                &[(tr("Dark").into(), t == Theme::Dark, set(Theme::Dark)), (tr("Light").into(), t == Theme::Light, set(Theme::Light)), (tr("Like Windows").into(), t == Theme::Auto, set(Theme::Auto))],
            );
            a.cut_top(14.0);
            ui.text(tr("Place on the screen"), a.cut_top(24.0), 12.5, 600, c.dim);
            let e = st.cfg.bar.edge;
            let set = |e: Edge| Act::Set(Rc::new(move |c| c.bar.edge = e));
            ui.segments(a.cut_top(40.0), &[(tr("Bottom").into(), e == Edge::Bottom, set(Edge::Bottom)), (tr("Top").into(), e == Edge::Top, set(Edge::Top))]);
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(0)));
            ui.button(next, None, tr("Continue"), Kind::Primary, Act::Open(What::Welcome(2)));
        }
        _ => {
            head(ui, &mut a, tr("How deep should it go?"), tr("Everything here can be undone with one click."));
            let g = &st.cfg.general;
            let auto_hide = st.cfg.bar.hide != Hide::Never;
            type Row<'a> = (&'a str, &'a str, bool, Act);
            let rows: [Row; 4] = [
                (tr("Hide Windows taskbar"), tr("Hides the Windows taskbar in the background while this runs"), g.replace_taskbar, Act::Set(Rc::new(|c| c.general.replace_taskbar ^= true))),
                (tr("Auto-hide bar in background"), tr("Tucks the bar away when apps cover it; touch the edge to peek"), auto_hide, {
                    let on = !auto_hide;
                    Act::Set(Rc::new(move |c| {
                        c.bar.hide = if on { Hide::Covered } else { Hide::Never };
                        if on {
                            c.bar.reserve_space = false;
                        }
                    }))
                }),
                (tr("Windows key and Alt+Tab"), tr("Open Start and the window switcher from here"), g.win_key && g.alt_tab, {
                    let on = !(g.win_key && g.alt_tab);
                    Act::Set(Rc::new(move |c| (c.general.win_key, c.general.alt_tab) = (on, on)))
                }),
                (tr("Start with Windows"), tr("Be there right after signing in"), st.autostart, Act::Autostart(!st.autostart)),
            ];
            for (t, s, on, act) in rows {
                let r = a.cut_top(58.0).inset(0.0, 3.5);
                ui.card(r);
                let pad = 16.0;
                let q = r.inset(pad, 0.0);
                ui.text(t, rect(q.x, q.y + 6.0, q.w - 60.0, 20.0), 13.5, 600, c.text);
                ui.text(s, rect(q.x, q.y + 26.0, q.w - 60.0, 18.0), 11.8, 400, c.dim);
                ui.toggle(r, pad, 16.0, on, t, act);
            }
            ui.button(foot.cut_right(110.0).inset(6.0, 0.0), None, tr("Back"), Kind::Quiet, Act::Open(What::Welcome(1)));
            ui.button(next, None, tr("Start"), Kind::Primary, Act::Close);
        }
    }
}
fn head(ui: &mut Ui, a: &mut Rect, title: &str, sub: &str) {
    ui.text(title, a.cut_top(34.0), 24.0, 600, ui.c.text);
    ui.text(sub, a.cut_top(22.0), 13.5, 400, ui.c.dim);
    a.cut_top(14.0);
}
/// The HyperUI Caelestia-inspired orbital mark.
pub fn mark(ui: &Ui, r: Rect) {
    let c = ui.c;
    let rad = r.h * 0.38;
    ui.p.ring(r.cx(), r.cy(), rad, (r.h * 0.11).max(2.0), 0.78, c.accent, c.accent.alpha(0.22));
    ui.p.circle(r.cx(), r.cy(), r.h * 0.145, c.accent.mix(c.text, 0.55));
    ui.p.circle(r.cx() + rad * 0.72, r.cy() - rad * 0.72, (r.h * 0.085).max(1.8), c.text);
}
