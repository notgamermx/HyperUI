//! HyperUI — Clean-room Windows 11 floating glass shell binary.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod calc;
mod config;
mod search;
mod state;
mod views;

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hyperui_anim::FrameClock;
use hyperui_render::{apply_glass_backdrop, BackdropKind, DwmThumbnail, SurfaceRenderer};
use hyperui_theme::{Point, Rect, SurfaceStyle};
use hyperui_win32::appbar::{AppBar, AppBarEdge};
use hyperui_win32::media::MediaInfo;
use hyperui_win32::native::IconBitmap;
use hyperui_win32::system::RadioStatus;
use hyperui_win32::taskbar::TaskbarGuard;
use hyperui_win32::telemetry::TelemetrySampler;
use hyperui_win32::tray::{
    TrayIcon, HYPERUI_WINDOW_CLASS, WM_HYPERUI_QUIT, WM_HYPERUI_SHOW_SETTINGS, WM_HYPERUI_TRAY,
};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetStockObject, ScreenToClient, ValidateRect, BLACK_BRUSH, HBRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, TrackMouseEvent, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK,
    VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, GetWindowRect,
    KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW, SetTimer, SetWindowPos, ShowWindow,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW,
    MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_CHAR,
    WM_CLIPBOARDUPDATE, WM_DESTROY, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
};

use crate::config::BarEdge;
use crate::state::{ActiveOverlay, AppState, DashboardTab, StartContextMenu, UiAction};
use crate::views::{
    active_overlay_height, render_ui, BAR_HEADROOM, BAR_HEIGHT, BAR_MARGIN, OVERLAY_GAP,
};

const BACKDROP_WINDOW_CLASS: windows::core::PCWSTR = w!("HyperUIGlassBackdropWindow");

const TIMER_ANIM_ID: usize = 1;
const TIMER_POLL_ID: usize = 2;
const TIMER_TASKBAR_ID: usize = 3;

const HOTKEY_START: i32 = 101;
const HOTKEY_CLIPBOARD: i32 = 102;
const HOTKEY_SWITCHER: i32 = 103;

#[derive(Default)]
struct BgPolledState {
    radios: RadioStatus,
    brightness: Option<u8>,
    media: MediaInfo,
    media_art: Option<(u64, IconBitmap)>,
    media_art_key: String,
}

struct ShellRuntime {
    hwnd: HWND,
    backdrop_hwnd: HWND,
    backdrop_dark: bool,
    backdrop_surface: SurfaceStyle,
    backdrop_visible: bool,
    appbar: Option<AppBar>,
    bg_state: Arc<Mutex<BgPolledState>>,
    state: AppState,
    renderer: SurfaceRenderer,
    thumbs: Vec<DwmThumbnail>,
    telemetry: TelemetrySampler,
    clock: FrameClock,
    own_pid: u32,
    anim_timer_active: bool,
    pending_repaint: bool,
    last_paint_at: Instant,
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

    let showcase_mode = args.iter().any(|a| a == "--showcase");
    let trial_mode = args.iter().any(|a| a == "--try") || showcase_mode;

    // If an instance is already running, open its Settings panel instead of duplicating.
    if hyperui_win32::tray::signal_existing_settings() {
        return;
    }

    hyperui_win32::init_process();

    // Panic hook to guarantee native Windows taskbar & AppBar restoration even on unexpected panics.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hyperui_win32::appbar::emergency_unregister();
        hyperui_win32::taskbar::restore_taskbar();
        prev_hook(info);
    }));

    if let Err(err) = run_shell(trial_mode, showcase_mode) {
        hyperui_win32::appbar::emergency_unregister();
        hyperui_win32::taskbar::restore_taskbar();
        eprintln!("HyperUI startup failed: {err:?}");
    }
}

fn run_shell(trial_mode: bool, showcase_mode: bool) -> windows::core::Result<()> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        hIcon: hyperui_win32::tray::load_app_icon(),
        hIconSm: hyperui_win32::tray::load_app_icon_small(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        lpszClassName: HYPERUI_WINDOW_CLASS,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
        let backdrop_wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(backdrop_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: hyperui_win32::tray::load_app_icon(),
            hIconSm: hyperui_win32::tray::load_app_icon_small(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: BACKDROP_WINDOW_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&backdrop_wc);
    }

    let mon = hyperui_win32::windows::primary_monitor();
    let initial_h = (BAR_HEIGHT + BAR_MARGIN * 2.0 + BAR_HEADROOM) as i32;
    let initial_y = mon.work_y + mon.work_height - initial_h;

    let backdrop_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            BACKDROP_WINDOW_CLASS,
            w!("HyperUIBackdrop"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            HWND::default(),
            None,
            hinstance,
            None,
        )?
    };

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

    let mut state = AppState::new(trial_mode, showcase_mode);
    let own_pid = std::process::id();
    state.windows = hyperui_win32::windows::enumerate_app_windows(own_pid);
    state.apps = hyperui_win32::apps::scan_start_menu_apps();
    state.init_default_pins();
    if !showcase_mode {
        state.audio = hyperui_win32::audio::get_audio_state();
        if let Some(clip) = hyperui_win32::clipboard::read_clipboard_text() {
            state.record_clipboard(clip);
        }
    }

    // Spawn a dedicated MTA background thread for all WinRT & WMI polling so the STA UI thread NEVER blocks or deadlocks.
    let bg_state = Arc::new(Mutex::new(BgPolledState::default()));
    let bg_stop = Arc::new(AtomicBool::new(false));
    {
        let bg_state_worker = Arc::clone(&bg_state);
        let bg_stop_worker = Arc::clone(&bg_stop);
        std::thread::spawn(move || {
            hyperui_win32::system::init_mta_thread();
            let mut art_seq: u64 = 1;
            let mut last_art_key = String::new();
            let mut last_art: Option<(u64, IconBitmap)> = None;

            // Fetch initial brightness once on the background thread.
            let initial_brightness = hyperui_win32::system::get_brightness_percent();
            if let Ok(mut guard) = bg_state_worker.lock() {
                guard.brightness = initial_brightness;
            }

            while !bg_stop_worker.load(Ordering::Relaxed) {
                let radios = hyperui_win32::system::poll_radio_status();
                let media = hyperui_win32::media::poll_media_info();
                let key = if media.has_session && !media.title.is_empty() {
                    format!("{}|{}", media.title, media.artist)
                } else {
                    String::new()
                };
                if key != last_art_key {
                    last_art_key = key.clone();
                    if key.is_empty() {
                        last_art = None;
                    } else {
                        art_seq = art_seq.wrapping_add(1);
                        let cache_id = 0x4000_0000_0000_0000u64 ^ art_seq;
                        last_art =
                            hyperui_win32::media::fetch_album_art(160).map(|bmp| (cache_id, bmp));
                    }
                }
                if let Ok(mut guard) = bg_state_worker.lock() {
                    guard.radios = radios;
                    guard.media = media;
                    guard.media_art = last_art.clone();
                    guard.media_art_key = last_art_key.clone();
                }
                std::thread::sleep(Duration::from_millis(1000));
            }
        });
    }

    let initial_dark = state.palette.is_dark;
    let initial_surface = state.config.surface;
    apply_glass_backdrop(
        backdrop_hwnd,
        backdrop_kind_for(initial_surface),
        initial_dark,
        true,
    );

    hyperui_win32::clipboard::register_listener(hwnd);
    if !trial_mode && state.config.hotkeys_enabled {
        sync_hotkeys(hwnd, true);
    }

    let renderer = SurfaceRenderer::new()?;
    let taskbar_guard = TaskbarGuard::acquire(trial_mode);
    let appbar = AppBar::new();
    let tray = Some(TrayIcon::install(
        hwnd,
        if showcase_mode {
            "HyperUI (Showcase Mode)"
        } else if trial_mode {
            "HyperUI (Trial Mode)"
        } else {
            "HyperUI"
        },
    ));

    RUNTIME.with(|slot| {
        *slot.borrow_mut() = Some(ShellRuntime {
            hwnd,
            backdrop_hwnd,
            backdrop_dark: initial_dark,
            backdrop_surface: initial_surface,
            backdrop_visible: false,
            appbar,
            bg_state,
            state,
            renderer,
            thumbs: Vec::new(),
            telemetry: TelemetrySampler::new(),
            clock: FrameClock::new(),
            own_pid,
            anim_timer_active: true,
            pending_repaint: false,
            last_paint_at: Instant::now(),
            _taskbar_guard: taskbar_guard,
            _tray: tray,
        });
    });

    sync_appbar_reservation();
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
        let _ = DestroyWindow(backdrop_hwnd);
    }

    bg_stop.store(true, Ordering::Relaxed);
    RUNTIME.with(|slot| {
        *slot.borrow_mut() = None;
    });
    Ok(())
}

unsafe extern "system" fn backdrop_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn backdrop_kind_for(surface: SurfaceStyle) -> BackdropKind {
    match surface {
        SurfaceStyle::Glass => BackdropKind::Acrylic,
        SurfaceStyle::Tonal => BackdropKind::Mica,
    }
}

fn sync_appbar_reservation() {
    RUNTIME.with(|slot| {
        let Ok(mut borrow) = slot.try_borrow_mut() else {
            return;
        };
        let Some(rt) = borrow.as_mut() else { return };
        let should_reserve =
            !rt.state.trial_mode && !rt.state.taskbar_restored && !rt.state.config.auto_hide;
        let dpi = hyperui_win32::windows::window_dpi(rt.hwnd);
        let scale = dpi / 96.0;
        let reserve_px = ((BAR_HEIGHT + BAR_MARGIN * 1.5) * scale).round() as i32;
        let edge = match rt.state.config.bar_edge {
            BarEdge::Top => AppBarEdge::Top,
            BarEdge::Bottom => AppBarEdge::Bottom,
        };
        if let Some(appbar) = rt.appbar.as_mut() {
            if should_reserve {
                appbar.reserve(edge, reserve_px);
            } else {
                appbar.release();
            }
        }
    });
}

fn ensure_anim_timer(rt: &mut ShellRuntime) {
    if !rt.anim_timer_active {
        let _ = rt.clock.tick();
        unsafe {
            SetTimer(rt.hwnd, TIMER_ANIM_ID, 16, None);
        }
        rt.anim_timer_active = true;
    }
}

fn sync_backdrop_window(rt: &mut ShellRuntime, scale: f32) {
    let show = !matches!(rt.state.overlay, ActiveOverlay::None | ActiveOverlay::DockMenu)
        && rt.state.active_overlay_rect.is_some()
        && (!rt.state.config.overlay_animations || rt.state.overlay_anim.value() > 0.72);

    if show {
        if rt.backdrop_dark != rt.state.palette.is_dark
            || rt.backdrop_surface != rt.state.config.surface
        {
            rt.backdrop_dark = rt.state.palette.is_dark;
            rt.backdrop_surface = rt.state.config.surface;
            apply_glass_backdrop(
                rt.backdrop_hwnd,
                backdrop_kind_for(rt.backdrop_surface),
                rt.backdrop_dark,
                true,
            );
        }

        if let Some(panel) = rt.state.active_overlay_rect {
            let mut host_rc = RECT::default();
            unsafe {
                let _ = GetWindowRect(rt.hwnd, &mut host_rc);
            }
            // Inset by 10 logical px so DWM's rectangular blur stays strictly inside our wavy Bezier panel waist.
            let inset = panel.inset(10.0, 10.0);
            let bx = host_rc.left + (inset.x * scale).round() as i32;
            let by = host_rc.top + (inset.y * scale).round() as i32;
            let bw = (inset.w * scale).round().max(1.0) as i32;
            let bh = (inset.h * scale).round().max(1.0) as i32;
            unsafe {
                let _ = SetWindowPos(
                    rt.backdrop_hwnd,
                    rt.hwnd,
                    bx,
                    by,
                    bw,
                    bh,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            rt.backdrop_visible = true;
        }
    } else if rt.backdrop_visible {
        unsafe {
            let _ = ShowWindow(rt.backdrop_hwnd, SW_HIDE);
        }
        rt.backdrop_visible = false;
    }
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
        let Ok(mut borrow) = slot.try_borrow_mut() else {
            return;
        };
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
                BAR_HEADROOM
            };
        let phys_h = (logical_h * scale).round() as i32;

        let (base_y, base_h) = if rt.state.trial_mode || rt.state.taskbar_restored {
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
        rt.pending_repaint = false;
        rt.last_paint_at = Instant::now();
        if rt.state.has_active_animations() {
            ensure_anim_timer(rt);
        }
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
        sync_backdrop_window(rt, scale);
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
        let Ok(mut borrow) = slot.try_borrow_mut() else {
            return;
        };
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
        rt.pending_repaint = false;
        rt.last_paint_at = Instant::now();
        if rt.state.has_active_animations() {
            ensure_anim_timer(rt);
        }
        sync_switcher_thumbs(rt, hwnd, scale);
        sync_backdrop_window(rt, scale);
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
                let Ok(borrow) = slot.try_borrow() else {
                    return;
                };
                if let Some(rt) = borrow.as_ref() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let logical = Point::new(pt.x as f32 / scale, pt.y as f32 / scale);
                    hit_ui = rt.state.overlay != ActiveOverlay::None
                        || rt.state.dragging_volume_rect.is_some()
                        || rt.state.dragging_brightness_rect.is_some()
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
            let mut paint_now = false;
            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    if (rt.state.cursor.x - pt.x).abs() < 0.35
                        && (rt.state.cursor.y - pt.y).abs() < 0.35
                    {
                        return;
                    }
                    rt.state.cursor = pt;
                    if let Some(slider) = rt.state.dragging_volume_rect {
                        let frac = ((pt.x - slider.x) / slider.w.max(1.0)).clamp(0.0, 1.0);
                        let pct = (frac * 100.0).round() as u8;
                        rt.state.set_volume_live(pct);
                    } else if let Some(slider) = rt.state.dragging_brightness_rect {
                        let frac = ((pt.x - slider.x) / slider.w.max(1.0)).clamp(0.0, 1.0);
                        let pct = (frac * 100.0).round() as u8;
                        rt.state.set_brightness_live(pct);
                    }
                    rt.state.update_dock_hover_targets();
                    rt.pending_repaint = true;
                    ensure_anim_timer(rt);
                    if rt.last_paint_at.elapsed() >= Duration::from_millis(14) {
                        paint_now = true;
                    }
                }
            });
            if paint_now {
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    rt.state.cursor = Point::new(-1.0, -1.0);
                    rt.state.update_dock_hover_targets();
                    ensure_anim_timer(rt);
                }
            });
            paint_host_window();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut started_drag = false;
            let mut seeked = false;
            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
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
                    } else if let Some(slider) = rt.state.brightness_slider_rect {
                        if slider.contains(pt) {
                            rt.state.dragging_brightness_rect = Some(slider);
                            let frac = ((pt.x - slider.x) / slider.w.max(1.0)).clamp(0.0, 1.0);
                            let pct = (frac * 100.0).round() as u8;
                            rt.state.set_brightness_live(pct);
                            started_drag = true;
                        }
                    } else if let Some(seek_r) = rt.state.media_seek_rect {
                        if seek_r.contains(pt) {
                            let frac = ((pt.x - seek_r.x) / seek_r.w.max(1.0)).clamp(0.0, 1.0);
                            seeked = rt.state.seek_media_fraction(frac);
                        }
                    }
                }
            });
            if started_drag {
                SetCapture(hwnd);
                paint_host_window();
            } else if seeked {
                paint_host_window();
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut needs_resize = false;
            let mut needs_appbar_sync = false;
            let mut should_focus = false;
            let mut should_quit = false;
            let mut was_dragging = false;

            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    if rt.state.dragging_volume_rect.take().is_some()
                        || rt.state.dragging_brightness_rect.take().is_some()
                    {
                        was_dragging = true;
                        return;
                    }
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    rt.state.cursor = pt;
                    let prev_rendered = rt.state.rendered_overlay;
                    let prev_overlay = rt.state.overlay;
                    let prev_edge = rt.state.config.bar_edge;
                    let prev_auto_hide = rt.state.config.auto_hide;
                    let prev_taskbar_restored = rt.state.taskbar_restored;
                    let prev_hotkeys = rt.state.config.hotkeys_enabled;
                    let prev_todo_active = rt.state.todo_input_active;

                    if let Some(hit) = rt
                        .state
                        .hit_targets
                        .iter()
                        .rev()
                        .find(|h| h.rect.contains(pt))
                        .cloned()
                    {
                        rt.state.handle_action(hit.action);
                    } else if rt.state.start_context_menu.is_some() {
                        rt.state.start_context_menu = None;
                    } else if rt.state.overlay != ActiveOverlay::None
                        && !rt
                            .state
                            .active_overlay_rect
                            .map(|r| r.contains(pt))
                            .unwrap_or(false)
                    {
                        rt.state.set_overlay(ActiveOverlay::None);
                    }
                    ensure_anim_timer(rt);

                    if rt.state.config.bar_edge != prev_edge
                        || rt.state.config.auto_hide != prev_auto_hide
                        || rt.state.taskbar_restored != prev_taskbar_restored
                    {
                        needs_appbar_sync = true;
                        needs_resize = true;
                    }
                    if rt.state.rendered_overlay != prev_rendered {
                        needs_resize = true;
                    }
                    if (rt.state.overlay != prev_overlay
                        && matches!(
                            rt.state.overlay,
                            ActiveOverlay::Start
                                | ActiveOverlay::Switcher
                                | ActiveOverlay::Clipboard
                        ))
                        || (!prev_todo_active && rt.state.todo_input_active)
                    {
                        should_focus = true;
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

            if needs_appbar_sync {
                sync_appbar_reservation();
            }
            if needs_resize {
                reposition_host_window();
            } else if !should_quit {
                paint_host_window();
            }
            if should_focus && !should_quit {
                hyperui_win32::windows::focus_window(hwnd);
            }
            if should_quit {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut needs_resize = false;
            let mut needs_paint = false;
            let mut should_focus = false;
            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    rt.state.cursor = pt;
                    let prev_rendered = rt.state.rendered_overlay;

                    if let Some(ctx) = rt
                        .state
                        .dock_orb_targets
                        .iter()
                        .find(|o| o.rect.contains(pt))
                        .and_then(|o| o.context.clone())
                    {
                        rt.state.open_dock_context_menu(ctx);
                        ensure_anim_timer(rt);
                        should_focus = true;
                        needs_paint = true;
                    } else if rt.state.overlay == ActiveOverlay::Start {
                        if let Some(card) = rt
                            .state
                            .start_card_targets
                            .iter()
                            .find(|c| c.rect.contains(pt))
                        {
                            rt.state.start_context_menu = Some(StartContextMenu {
                                app_idx: card.app_idx,
                                anchor: pt,
                            });
                            needs_paint = true;
                        } else if rt.state.start_context_menu.take().is_some() {
                            needs_paint = true;
                        }
                    } else if rt.state.overlay == ActiveOverlay::DockMenu {
                        rt.state.set_overlay(ActiveOverlay::None);
                        ensure_anim_timer(rt);
                        needs_paint = true;
                    }

                    if rt.state.rendered_overlay != prev_rendered {
                        needs_resize = true;
                    }
                }
            });
            if needs_resize {
                reposition_host_window();
            } else if needs_paint {
                paint_host_window();
            }
            if should_focus {
                hyperui_win32::windows::focus_window(hwnd);
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut closed = false;
            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let pt = Point::new(x_px / scale, y_px / scale);
                    if let Some(target_hwnd) = rt
                        .state
                        .dock_orb_targets
                        .iter()
                        .find(|o| o.rect.contains(pt))
                        .and_then(|o| o.hwnd)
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
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                    let logical = Point::new(pt.x as f32 / scale, pt.y as f32 / scale);
                    if rt.state.overlay == ActiveOverlay::Start
                        && rt
                            .state
                            .start_scroll_rect
                            .map(|r| r.contains(logical))
                            .unwrap_or(false)
                    {
                        let step = if delta > 0 { -58.0 } else { 58.0 };
                        let next =
                            (rt.state.start_scroll + step).clamp(0.0, rt.state.start_max_scroll);
                        if (next - rt.state.start_scroll).abs() > 0.5 {
                            rt.state.start_scroll = next;
                            rt.state.start_context_menu = None;
                            changed = true;
                        }
                    } else if rt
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
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    if let Some(c) = ch {
                        if !c.is_control() {
                            if rt.state.overlay == ActiveOverlay::Start {
                                rt.state.search_query.push(c);
                            } else if rt.state.overlay == ActiveOverlay::Home
                                && rt.state.dashboard_tab == DashboardTab::Todo
                                && rt.state.todo_input_active
                                && rt.state.todo_input.chars().count() < 80
                            {
                                rt.state.todo_input.push(c);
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
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    let typing_todo = rt.state.overlay == ActiveOverlay::Home
                        && rt.state.dashboard_tab == DashboardTab::Todo
                        && rt.state.todo_input_active;

                    if typing_todo && vk == VK_ESCAPE.0 {
                        rt.state.todo_input_active = false;
                        rt.state.todo_input.clear();
                    } else if typing_todo && vk == VK_BACK.0 {
                        rt.state.todo_input.pop();
                    } else if typing_todo && vk == VK_RETURN.0 {
                        rt.state.handle_action(UiAction::AddTodo);
                    } else if vk == VK_ESCAPE.0 && rt.state.overlay != ActiveOverlay::None {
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
            let mut opened = false;
            RUNTIME.with(|slot| {
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    match id {
                        HOTKEY_START => rt.state.set_overlay(ActiveOverlay::Start),
                        HOTKEY_CLIPBOARD => rt.state.set_overlay(ActiveOverlay::Clipboard),
                        HOTKEY_SWITCHER => rt.state.set_overlay(ActiveOverlay::Switcher),
                        _ => {}
                    }
                    opened = rt.state.overlay != ActiveOverlay::None;
                }
            });
            reposition_host_window();
            if opened {
                hyperui_win32::windows::focus_window(hwnd);
            }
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
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
                if let Some(rt) = borrow.as_mut() {
                    if wparam.0 == TIMER_ANIM_ID {
                        // Auto-hide edge detection using screen cursor coordinates.
                        if rt.state.config.auto_hide {
                            let pinned_open = rt.state.overlay != ActiveOverlay::None
                                || rt.state.rendered_overlay != ActiveOverlay::None
                                || rt.state.dragging_volume_rect.is_some()
                                || rt.state.dragging_brightness_rect.is_some()
                                || rt.state.is_focus_alert_active();
                            if pinned_open {
                                rt.state.auto_hide_leave_at = None;
                                rt.state.set_bar_revealed(true);
                            } else if let Some((cx, cy)) =
                                hyperui_win32::windows::cursor_pos_screen()
                            {
                                let mon = hyperui_win32::windows::primary_monitor();
                                let in_x = cx >= mon.x && cx < mon.x + mon.width;
                                let scale = hyperui_win32::windows::window_dpi(hwnd) / 96.0;
                                let bar_band =
                                    ((BAR_HEIGHT + BAR_MARGIN * 2.0) * scale).round() as i32;
                                let edge_trigger = 5;
                                let (base_y, base_h) =
                                    if rt.state.trial_mode || rt.state.taskbar_restored {
                                        (mon.work_y, mon.work_height)
                                    } else {
                                        (mon.y, mon.height)
                                    };
                                let near_edge = in_x
                                    && match rt.state.config.bar_edge {
                                        BarEdge::Bottom => cy >= base_y + base_h - edge_trigger,
                                        BarEdge::Top => cy <= base_y + edge_trigger,
                                    };
                                let inside_bar = in_x
                                    && match rt.state.config.bar_edge {
                                        BarEdge::Bottom => cy >= base_y + base_h - bar_band,
                                        BarEdge::Top => cy <= base_y + bar_band,
                                    };
                                if near_edge || (rt.state.auto_hide_shown && inside_bar) {
                                    rt.state.auto_hide_leave_at = None;
                                    rt.state.set_bar_revealed(true);
                                } else if rt.state.auto_hide_shown {
                                    let leave_at = *rt
                                        .state
                                        .auto_hide_leave_at
                                        .get_or_insert_with(Instant::now);
                                    if leave_at.elapsed() >= Duration::from_millis(450) {
                                        rt.state.set_bar_revealed(false);
                                    }
                                }
                            }
                        }

                        let dt = rt.clock.tick();
                        let (dirty, resize) = rt.state.step_animations(dt);
                        if dirty || rt.pending_repaint {
                            repaint = true;
                        }
                        if resize {
                            needs_resize = true;
                        }
                        // Sleep the 60 Hz timer when completely settled for 0% idle CPU.
                        if !dirty
                            && !resize
                            && !rt.pending_repaint
                            && !rt.state.config.auto_hide
                            && !rt.state.has_active_animations()
                        {
                            let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                            rt.anim_timer_active = false;
                        }
                    } else if wparam.0 == TIMER_POLL_ID {
                        rt.state.windows =
                            hyperui_win32::windows::enumerate_app_windows(rt.own_pid);
                        rt.state.prune_window_caches();
                        if !rt.state.showcase_mode {
                            rt.state.telemetry = rt.telemetry.sample();
                            rt.state.push_cpu_sample(rt.state.telemetry.cpu_percent);
                            if rt.state.dragging_volume_rect.is_none() {
                                rt.state.audio = hyperui_win32::audio::get_audio_state();
                            }
                            if let Ok(bg) = rt.bg_state.try_lock() {
                                rt.state.radios = bg.radios;
                                if rt.state.dragging_brightness_rect.is_none()
                                    && rt.state.brightness_percent.is_none()
                                {
                                    rt.state.brightness_percent = bg.brightness;
                                }
                                let art_clone = if bg.media_art_key != rt.state.media_art_key {
                                    bg.media_art.clone()
                                } else {
                                    None
                                };
                                rt.state.apply_bg_media(
                                    bg.media.clone(),
                                    art_clone,
                                    &bg.media_art_key,
                                );
                            }
                        }
                        repaint = true;
                    } else if wparam.0 == TIMER_TASKBAR_ID
                        && !rt.state.trial_mode
                        && !rt.state.taskbar_restored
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
                let Ok(mut borrow) = slot.try_borrow_mut() else {
                    return;
                };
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
