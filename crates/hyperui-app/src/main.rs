//! HyperUI — Clean-room Windows 11 floating glass shell binary.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calc;
mod config;
mod search;
mod state;
mod views;

use std::cell::RefCell;

use hyperui_anim::FrameClock;
use hyperui_render::{DwmThumbnail, SurfaceRenderer};
use hyperui_theme::{Point, Rect};
use hyperui_win32::taskbar::TaskbarGuard;
use hyperui_win32::telemetry::TelemetrySampler;
use hyperui_win32::tray::{
    TrayIcon, HYPERUI_WINDOW_CLASS, WM_HYPERUI_QUIT, WM_HYPERUI_SHOW_SETTINGS, WM_HYPERUI_TRAY,
};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SetTimer, SetWindowPos, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, WM_CHAR, WM_CLIPBOARDUPDATE, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::config::BarEdge;
use crate::state::{ActiveOverlay, AppState};
use crate::views::{active_overlay_height, render_ui, BAR_HEIGHT, BAR_MARGIN, OVERLAY_GAP};

const TIMER_ANIM_ID: usize = 1;
const TIMER_POLL_ID: usize = 2;
const TIMER_TASKBAR_ID: usize = 3;

const HOTKEY_START: i32 = 101;
const HOTKEY_CLIPBOARD: i32 = 102;
const HOTKEY_SWITCHER: i32 = 103;

struct ShellRuntime {
    hwnd: HWND,
    state: AppState,
    renderer: SurfaceRenderer,
    thumbs: Vec<DwmThumbnail>,
    telemetry: TelemetrySampler,
    clock: FrameClock,
    own_pid: u32,
    _taskbar_guard: TaskbarGuard,
    _tray: Option<TrayIcon>,
}

thread_local! {
    static RUNTIME: RefCell<Option<ShellRuntime>> = const { RefCell::new(None) };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|a| a == "--restore") {
        hyperui_win32::taskbar::restore_taskbar();
        return;
    }

    if args.iter().any(|a| a == "--quit") {
        let _ = hyperui_win32::tray::signal_existing_quit();
        hyperui_win32::taskbar::restore_taskbar();
        return;
    }

    let trial_mode = args.iter().any(|a| a == "--try");

    // If an instance is already running, open its Settings panel instead of duplicating.
    if hyperui_win32::tray::signal_existing_settings() {
        return;
    }

    hyperui_win32::init_process();

    // Panic hook to guarantee native Windows taskbar restoration even on unexpected panics.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hyperui_win32::taskbar::restore_taskbar();
        prev_hook(info);
    }));

    if let Err(err) = run_shell(trial_mode) {
        hyperui_win32::taskbar::restore_taskbar();
        eprintln!("HyperUI startup failed: {err:?}");
    }
}

fn run_shell(trial_mode: bool) -> windows::core::Result<()> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        hIcon: hyperui_win32::tray::load_app_icon(),
        hIconSm: hyperui_win32::tray::load_app_icon(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: HYPERUI_WINDOW_CLASS,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let mon = hyperui_win32::windows::primary_monitor();
    let initial_h = (BAR_HEIGHT + BAR_MARGIN * 2.0) as i32;
    let initial_y = mon.work_y + mon.work_height - initial_h;

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            HYPERUI_WINDOW_CLASS,
            w!("HyperUI"),
            WS_POPUP | WS_VISIBLE,
            mon.work_x,
            initial_y,
            mon.work_width,
            initial_h,
            HWND::default(),
            None,
            hinstance,
            None,
        )?
    };

    let mut state = AppState::new(trial_mode);
    let own_pid = std::process::id();
    state.windows = hyperui_win32::windows::enumerate_app_windows(own_pid);
    state.apps = hyperui_win32::apps::scan_start_menu_apps();
    state.audio = hyperui_win32::audio::get_audio_state();
    state.media = hyperui_win32::media::poll_media_info();
    if let Some(clip) = hyperui_win32::clipboard::read_clipboard_text() {
        state.record_clipboard(clip);
    }

    hyperui_win32::clipboard::register_listener(hwnd);
    if !trial_mode && state.config.hotkeys_enabled {
        sync_hotkeys(hwnd, true);
    }

    let renderer = SurfaceRenderer::new()?;
    let taskbar_guard = TaskbarGuard::acquire(trial_mode);
    let tray = Some(TrayIcon::install(
        hwnd,
        if trial_mode {
            "HyperUI (Trial Mode)"
        } else {
            "HyperUI"
        },
    ));

    RUNTIME.with(|slot| {
        *slot.borrow_mut() = Some(ShellRuntime {
            hwnd,
            state,
            renderer,
            thumbs: Vec::new(),
            telemetry: TelemetrySampler::new(),
            clock: FrameClock::new(),
            own_pid,
            _taskbar_guard: taskbar_guard,
            _tray: tray,
        });
    });

    reposition_host_window();

    unsafe {
        // 1 Hz background poll for telemetry, windows, audio, and media.
        SetTimer(hwnd, TIMER_POLL_ID, 1000, None);
        // 60 Hz animation tick (can be stopped when settled for 0% idle CPU).
        SetTimer(hwnd, TIMER_ANIM_ID, 16, None);
        // Fast guard timer so Windows 11 Explorer cannot pop Shell_TrayWnd back over HyperUI.
        if !trial_mode {
            SetTimer(hwnd, TIMER_TASKBAR_ID, 250, None);
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = KillTimer(hwnd, TIMER_ANIM_ID);
        let _ = KillTimer(hwnd, TIMER_POLL_ID);
        let _ = KillTimer(hwnd, TIMER_TASKBAR_ID);
        hyperui_win32::clipboard::unregister_listener(hwnd);
        if !trial_mode {
            sync_hotkeys(hwnd, false);
        }
    }

    RUNTIME.with(|slot| {
        *slot.borrow_mut() = None;
    });
    Ok(())
}

fn sync_hotkeys(hwnd: HWND, enable: bool) {
    unsafe {
        if enable {
            let _ = RegisterHotKey(
                hwnd,
                HOTKEY_START,
                HOT_KEY_MODIFIERS(MOD_ALT.0),
                VK_SPACE.0 as u32,
            );
            let _ = RegisterHotKey(
                hwnd,
                HOTKEY_CLIPBOARD,
                HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_SHIFT.0),
                b'V' as u32,
            );
            let _ = RegisterHotKey(
                hwnd,
                HOTKEY_SWITCHER,
                HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_SHIFT.0),
                VK_TAB.0 as u32,
            );
        } else {
            let _ = UnregisterHotKey(hwnd, HOTKEY_START);
            let _ = UnregisterHotKey(hwnd, HOTKEY_CLIPBOARD);
            let _ = UnregisterHotKey(hwnd, HOTKEY_SWITCHER);
        }
    }
}

fn reposition_host_window() {
    RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(rt) = borrow.as_mut() else { return };
        let mon = hyperui_win32::windows::primary_monitor();
        let dpi = hyperui_win32::windows::window_dpi(rt.hwnd);
        let scale = dpi / 96.0;

        let overlay_h = active_overlay_height(rt.state.rendered_overlay);
        let logical_h = BAR_HEIGHT
            + BAR_MARGIN * 2.0
            + if overlay_h > 0.0 {
                overlay_h + OVERLAY_GAP
            } else {
                0.0
            };
        let phys_h = (logical_h * scale).round() as i32;

        let (base_y, base_h) = if rt.state.trial_mode {
            (mon.work_y, mon.work_height)
        } else {
            (mon.y, mon.height)
        };

        let y = match rt.state.config.bar_edge {
            BarEdge::Bottom => base_y + base_h - phys_h,
            BarEdge::Top => base_y,
        };

        let pw = mon.width.max(1) as u32;
        let ph = phys_h.max(1) as u32;
        let lw = pw as f32 / scale;
        let lh = ph as f32 / scale;
        let hwnd = rt.hwnd;
        let state = &mut rt.state;
        // Atomically move, resize, and swap the layered bitmap in one DWM commit (no stretch glitch!).
        let _ = rt.renderer.draw_at(hwnd, mon.x, y, pw, ph, dpi, |canvas| {
            render_ui(canvas, state, lw, lh);
        });
        sync_switcher_thumbs(rt, hwnd, scale);

        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
    });
}

fn sync_switcher_thumbs(rt: &mut ShellRuntime, hwnd: HWND, scale: f32) {
    rt.thumbs.clear();
    if rt.state.rendered_overlay == ActiveOverlay::Switcher {
        let opacity = if rt.state.config.overlay_animations {
            (rt.state.overlay_anim.value().clamp(0.0, 1.0) * 245.0).round() as u8
        } else {
            245
        };
        if opacity < 10 {
            return;
        }
        for &(src_hwnd, logical_rect) in &rt.state.switcher_thumb_slots {
            let phys = Rect::new(
                logical_rect.x * scale,
                logical_rect.y * scale,
                logical_rect.w * scale,
                logical_rect.h * scale,
            );
            if let Ok(thumb) = DwmThumbnail::register(hwnd, HWND(src_hwnd as *mut _)) {
                if thumb.update(phys, opacity, true).is_ok() {
                    rt.thumbs.push(thumb);
                }
            }
        }
    }
}

fn paint_host_window() {
    RUNTIME.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(rt) = borrow.as_mut() else { return };
        let hwnd = rt.hwnd;
        let (pw, ph) = hyperui_win32::windows::client_rect(hwnd);
        if pw == 0 || ph == 0 {
            return;
        }
        let dpi = hyperui_win32::windows::window_dpi(hwnd);
        let scale = dpi / 96.0;
        let lw = pw as f32 / scale;
        let lh = ph as f32 / scale;
        let state = &mut rt.state;
        let _ = rt.renderer.draw(hwnd, pw, ph, dpi, |canvas| {
            render_ui(canvas, state, lw, lh);
        });
        sync_switcher_thumbs(rt, hwnd, scale);
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_host_window();
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut hit_ui = false;
            RUNTIME.with(|slot| {
                let borrow = slot.borrow();
                if let Some(rt) = borrow.as_ref() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let logical = Point::new(pt.x as f32 / scale, pt.y as f32 / scale);
                    hit_ui = rt.state.overlay != ActiveOverlay::None
                        || rt.state.dragging_volume_rect.is_some()
                        || rt
                            .state
                            .interactive_regions
                            .iter()
                            .any(|r| r.contains(logical));
                }
            });
            if hit_ui {
                LRESULT(HTCLIENT as isize)
            } else {
                LRESULT(HTTRANSPARENT as isize)
            }
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    rt.state.cursor = pt;
                    if let Some(slider) = rt.state.dragging_volume_rect {
                        let frac = ((pt.x - slider.x) / slider.w.max(1.0)).clamp(0.0, 1.0);
                        let pct = (frac * 100.0).round() as u8;
                        rt.state.set_volume_live(pct);
                    }
                    rt.state.update_dock_hover_targets();
                }
            });
            paint_host_window();
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    rt.state.cursor = Point::new(-1.0, -1.0);
                    rt.state.update_dock_hover_targets();
                }
            });
            paint_host_window();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut started_drag = false;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    rt.state.cursor = pt;
                    if let Some(&slider) = rt
                        .state
                        .volume_slider_rects
                        .iter()
                        .rev()
                        .find(|r| r.contains(pt))
                    {
                        rt.state.dragging_volume_rect = Some(slider);
                        let frac = ((pt.x - slider.x) / slider.w.max(1.0)).clamp(0.0, 1.0);
                        let pct = (frac * 100.0).round() as u8;
                        rt.state.set_volume_live(pct);
                        started_drag = true;
                    }
                }
            });
            if started_drag {
                SetCapture(hwnd);
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut needs_resize = false;
            let mut should_quit = false;
            let mut was_dragging = false;

            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    if rt.state.dragging_volume_rect.take().is_some() {
                        was_dragging = true;
                        return;
                    }
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    rt.state.cursor = pt;
                    let prev_rendered = rt.state.rendered_overlay;
                    let prev_edge = rt.state.config.bar_edge;
                    let prev_hotkeys = rt.state.config.hotkeys_enabled;

                    if let Some(hit) = rt
                        .state
                        .hit_targets
                        .iter()
                        .rev()
                        .find(|h| h.rect.contains(pt))
                        .cloned()
                    {
                        rt.state.handle_action(hit.action);
                    }

                    if rt.state.rendered_overlay != prev_rendered
                        || rt.state.config.bar_edge != prev_edge
                    {
                        needs_resize = true;
                    }
                    if !rt.state.trial_mode && rt.state.config.hotkeys_enabled != prev_hotkeys {
                        sync_hotkeys(hwnd, rt.state.config.hotkeys_enabled);
                    }
                    should_quit = rt.state.should_quit;
                }
            });

            if was_dragging {
                let _ = ReleaseCapture();
                paint_host_window();
                return LRESULT(0);
            }

            if needs_resize {
                reposition_host_window();
            } else if !should_quit {
                paint_host_window();
            }
            if should_quit {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut closed = false;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    if let Some(&(_, target_hwnd)) = rt
                        .state
                        .dock_window_rects
                        .iter()
                        .find(|(r, _)| r.contains(pt))
                    {
                        rt.state
                            .handle_action(crate::state::UiAction::CloseWindow(target_hwnd));
                        closed = true;
                    }
                }
            });
            if closed {
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut changed = false;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let logical = Point::new(pt.x as f32 / scale, pt.y as f32 / scale);
                    if rt
                        .state
                        .volume_scroll_rects
                        .iter()
                        .any(|r| r.contains(logical))
                    {
                        let step: i16 = if delta > 0 { 4 } else { -4 };
                        changed = rt.state.adjust_volume_delta(step);
                    }
                }
            });
            if changed {
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let ch = char::from_u32(wparam.0 as u32);
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    if rt.state.overlay == ActiveOverlay::Start {
                        if let Some(c) = ch {
                            if !c.is_control() {
                                rt.state.search_query.push(c);
                            }
                        }
                    }
                }
            });
            paint_host_window();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let mut needs_resize = false;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    if vk == VK_ESCAPE.0 && rt.state.overlay != ActiveOverlay::None {
                        rt.state.set_overlay(ActiveOverlay::None);
                        needs_resize = true;
                    } else if vk == VK_BACK.0 && rt.state.overlay == ActiveOverlay::Start {
                        rt.state.search_query.pop();
                    } else if vk == VK_RETURN.0 && rt.state.overlay == ActiveOverlay::Start {
                        let q = rt.state.search_query.clone();
                        if let Some(first) = search::rank_apps(&rt.state.apps, &q, 1).first() {
                            hyperui_win32::apps::launch_path(&first.path);
                            rt.state.set_overlay(ActiveOverlay::None);
                            needs_resize = true;
                        }
                    } else if vk == VK_TAB.0 && rt.state.overlay == ActiveOverlay::Switcher {
                        if !rt.state.windows.is_empty() {
                            rt.state.switcher_index =
                                (rt.state.switcher_index + 1) % rt.state.windows.len();
                        }
                    } else if vk == VK_RETURN.0 && rt.state.overlay == ActiveOverlay::Switcher {
                        if let Some(win) = rt.state.windows.get(rt.state.switcher_index) {
                            hyperui_win32::windows::activate_window(win.hwnd);
                            rt.state.set_overlay(ActiveOverlay::None);
                            needs_resize = true;
                        }
                    }
                }
            });
            if needs_resize {
                reposition_host_window();
            } else {
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    match id {
                        HOTKEY_START => rt.state.set_overlay(ActiveOverlay::Start),
                        HOTKEY_CLIPBOARD => rt.state.set_overlay(ActiveOverlay::Clipboard),
                        HOTKEY_SWITCHER => rt.state.set_overlay(ActiveOverlay::Switcher),
                        _ => {}
                    }
                }
            });
            reposition_host_window();
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            if let Some(text) = hyperui_win32::clipboard::read_clipboard_text() {
                RUNTIME.with(|slot| {
                    let mut borrow = slot.borrow_mut();
                    if let Some(rt) = borrow.as_mut() {
                        rt.state.record_clipboard(text);
                    }
                });
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let mut repaint = false;
            let mut needs_resize = false;
            let mut reassert_topmost = false;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    if wparam.0 == TIMER_ANIM_ID {
                        let dt = rt.clock.tick();
                        let (dirty, resize) = rt.state.step_animations(dt);
                        if dirty {
                            repaint = true;
                        }
                        if resize {
                            needs_resize = true;
                        }
                    } else if wparam.0 == TIMER_POLL_ID {
                        rt.state.telemetry = rt.telemetry.sample();
                        rt.state.push_cpu_sample(rt.state.telemetry.cpu_percent);
                        rt.state.windows =
                            hyperui_win32::windows::enumerate_app_windows(rt.own_pid);
                        if rt.state.dragging_volume_rect.is_none() {
                            rt.state.audio = hyperui_win32::audio::get_audio_state();
                        }
                        rt.state.media = hyperui_win32::media::poll_media_info();
                        repaint = true;
                    } else if wparam.0 == TIMER_TASKBAR_ID
                        && !rt.state.trial_mode
                        && hyperui_win32::taskbar::ensure_taskbar_hidden()
                    {
                        reassert_topmost = true;
                    }
                }
            });
            if reassert_topmost {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            if needs_resize {
                reposition_host_window();
            } else if repaint {
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_HYPERUI_TRAY => {
            if lparam.0 as u32 == WM_RBUTTONUP || lparam.0 as u32 == WM_LBUTTONUP {
                RUNTIME.with(|slot| {
                    let mut borrow = slot.borrow_mut();
                    if let Some(rt) = borrow.as_mut() {
                        rt.state.set_overlay(ActiveOverlay::Settings);
                    }
                });
                reposition_host_window();
            }
            LRESULT(0)
        }
        WM_HYPERUI_SHOW_SETTINGS => {
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    rt.state.set_overlay(ActiveOverlay::Settings);
                }
            });
            reposition_host_window();
            LRESULT(0)
        }
        WM_HYPERUI_QUIT | WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
