//! HyperUI — Clean-room Windows 11 floating glass shell binary.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calc;
mod config;
mod search;
mod state;
mod views;

use std::cell::RefCell;

use hyperui_anim::FrameClock;
use hyperui_render::{apply_glass_backdrop, BackdropKind, SurfaceRenderer};
use hyperui_theme::{Point, SurfaceStyle};
use hyperui_win32::taskbar::TaskbarGuard;
use hyperui_win32::telemetry::TelemetrySampler;
use hyperui_win32::tray::{
    TrayIcon, HYPERUI_WINDOW_CLASS, WM_HYPERUI_QUIT, WM_HYPERUI_SHOW_SETTINGS, WM_HYPERUI_TRAY,
};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, VK_BACK,
    VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, KillTimer, LoadCursorW,
    PostQuitMessage, RegisterClassExW, SetTimer, SetWindowPos, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, HWND_TOPMOST, IDC_ARROW, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, WM_CHAR,
    WM_CLIPBOARDUPDATE, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::config::BarEdge;
use crate::state::{ActiveOverlay, AppState};
use crate::views::{active_overlay_height, render_ui, BAR_HEIGHT, BAR_MARGIN, OVERLAY_GAP};

const TIMER_ANIM_ID: usize = 1;
const TIMER_POLL_ID: usize = 2;

const HOTKEY_START: i32 = 101;
const HOTKEY_CLIPBOARD: i32 = 102;
const HOTKEY_SWITCHER: i32 = 103;

struct ShellRuntime {
    hwnd: HWND,
    state: AppState,
    renderer: SurfaceRenderer,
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
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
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

    let backdrop = match state.config.surface {
        SurfaceStyle::Glass => BackdropKind::Acrylic,
        SurfaceStyle::Tonal => BackdropKind::Mica,
    };
    apply_glass_backdrop(hwnd, backdrop, state.palette.is_dark, true);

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
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = KillTimer(hwnd, TIMER_ANIM_ID);
        let _ = KillTimer(hwnd, TIMER_POLL_ID);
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

        let overlay_h = active_overlay_height(rt.state.overlay);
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

        unsafe {
            let _ = SetWindowPos(
                rt.hwnd,
                HWND_TOPMOST,
                mon.x,
                y,
                mon.width,
                phys_h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            let _ = InvalidateRect(rt.hwnd, None, false);
        }
    });
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let (pw, ph) = hyperui_win32::windows::client_rect(hwnd);
                    let dpi = hyperui_win32::windows::window_dpi(hwnd);
                    let scale = dpi / 96.0;
                    let lw = pw as f32 / scale;
                    let lh = ph as f32 / scale;
                    let state = &mut rt.state;
                    let _ = rt.renderer.draw(hwnd, pw, ph, dpi, |canvas| {
                        render_ui(canvas, state, lw, lh);
                    });
                }
            });
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    rt.state.cursor = Point::new(x_px / scale, y_px / scale);
                }
            });
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut needs_resize = false;
            let mut should_quit = false;

            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    rt.state.cursor = pt;
                    let prev_overlay = rt.state.overlay;
                    let prev_edge = rt.state.config.bar_edge;
                    let prev_dark = rt.state.palette.is_dark;
                    let prev_surf = rt.state.config.surface;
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

                    if rt.state.overlay != prev_overlay || rt.state.config.bar_edge != prev_edge {
                        needs_resize = true;
                    }
                    if !rt.state.trial_mode && rt.state.config.hotkeys_enabled != prev_hotkeys {
                        sync_hotkeys(hwnd, rt.state.config.hotkeys_enabled);
                    }
                    if rt.state.palette.is_dark != prev_dark || rt.state.config.surface != prev_surf
                    {
                        let bk = match rt.state.config.surface {
                            SurfaceStyle::Glass => BackdropKind::Acrylic,
                            SurfaceStyle::Tonal => BackdropKind::Mica,
                        };
                        apply_glass_backdrop(hwnd, bk, rt.state.palette.is_dark, true);
                    }
                    should_quit = rt.state.should_quit;
                }
            });

            if needs_resize {
                reposition_host_window();
            }
            if should_quit {
                PostQuitMessage(0);
            } else {
                let _ = InvalidateRect(hwnd, None, false);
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
            let _ = InvalidateRect(hwnd, None, false);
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
            }
            let _ = InvalidateRect(hwnd, None, false);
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
            RUNTIME.with(|slot| {
                let mut borrow = slot.borrow_mut();
                if let Some(rt) = borrow.as_mut() {
                    if wparam.0 == TIMER_ANIM_ID {
                        let dt = rt.clock.tick();
                        if rt.state.step_animations(dt) {
                            repaint = true;
                        }
                    } else if wparam.0 == TIMER_POLL_ID {
                        rt.state.telemetry = rt.telemetry.sample();
                        rt.state.windows =
                            hyperui_win32::windows::enumerate_app_windows(rt.own_pid);
                        rt.state.audio = hyperui_win32::audio::get_audio_state();
                        rt.state.media = hyperui_win32::media::poll_media_info();
                        repaint = true;
                    }
                }
            });
            if repaint {
                let _ = InvalidateRect(hwnd, None, false);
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
