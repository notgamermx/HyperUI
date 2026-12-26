//! Native Win32 layered overlay window hosting the floating glass bar.
//!
//! Uses `GetMessageW` so the shell consumes 0% CPU while idle, wakes an animation
//! timer only while springs are moving, and lets clicks pass through transparent
//! gaps between islands via `WM_NCHITTEST`.

use crate::{canvas::GlassCanvas, scene::render_bar_scene};
use hyper_core::{BarHit, BarLayout, BarPosition, Settings, ShellState};
use hyper_platform::{
    enumerate_apps, focus_window, local_clock_labels, primary_monitor, sample_system_stats,
    wallpaper_accent_color, CpuSampler, TaskbarGuard,
};
use hyper_shapes::{GlassPalette, Point};
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{copy_nonoverlapping, null, null_mut},
    time::Instant,
};
use tracing::info;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
    Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        ScreenToClient, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        GetWindowLongPtrW, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW, SetTimer,
        SetWindowLongPtrW, ShowWindow, TranslateMessage, UpdateLayeredWindow, GWLP_USERDATA,
        HTCLIENT, HTTRANSPARENT, IDC_ARROW, MSG, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_DESTROY,
        WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONUP, WM_TIMER, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    },
};

const TIMER_ANIMATION: usize = 1;
const TIMER_REFRESH: usize = 2;

struct BarHost {
    hwnd: HWND,
    settings: Settings,
    state: ShellState,
    layout: BarLayout,
    palette: GlassPalette,
    canvas: GlassCanvas,
    cpu_sampler: CpuSampler,
    origin_x: i32,
    origin_y: i32,
    animating: bool,
    last_tick: Instant,
    _taskbar_guard: TaskbarGuard,
}

impl BarHost {
    fn refresh_platform_data(&mut self) {
        self.state.apps = enumerate_apps(self.hwnd as usize);
        self.state.stats = sample_system_stats(&mut self.cpu_sampler);
        let (time_label, date_label) = local_clock_labels();
        self.state.time_label = time_label;
        self.state.date_label = date_label;

        let seed = if self.settings.theme.wallpaper_adaptive {
            wallpaper_accent_color()
        } else {
            None
        };
        self.palette = GlassPalette::from_seed(self.settings.theme.mode.into(), seed);
    }

    fn relayout_and_present(&mut self) {
        self.layout = BarLayout::compute(self.canvas.width() as f32, &self.settings, &self.state);
        render_bar_scene(&mut self.canvas, &self.layout, &self.state, &self.palette);
        present_layered(self.hwnd, self.origin_x, self.origin_y, &self.canvas);
    }

    fn ensure_animation_timer(&mut self) {
        if self.state.is_animating() && !self.animating {
            self.last_tick = Instant::now();
            unsafe {
                SetTimer(self.hwnd, TIMER_ANIMATION, 16, None);
            }
            self.animating = true;
        } else if !self.state.is_animating() && self.animating {
            unsafe {
                KillTimer(self.hwnd, TIMER_ANIMATION);
            }
            self.animating = false;
        }
    }
}

pub fn run(settings: Settings, try_mode: bool) -> Result<(), String> {
    let monitor = primary_monitor();
    let mut state = ShellState::new(&settings);
    state.try_mode = try_mode;

    let initial_layout = BarLayout::compute(monitor.work_width as f32, &settings, &state);
    let win_w = initial_layout.canvas_width.ceil() as i32;
    let win_h = initial_layout.canvas_height.ceil() as i32;
    let margin = settings.bar.edge_margin.round() as i32;

    let origin_x = monitor.work_x;
    let origin_y = match settings.bar.position {
        BarPosition::Bottom => {
            if try_mode {
                // Float cleanly above the existing Windows taskbar.
                monitor.work_y + monitor.work_height - win_h - margin
            } else {
                monitor.y + monitor.height - win_h - margin
            }
        }
        BarPosition::Top => monitor.work_y + margin,
    };

    let class_name = wide("HyperUIFloatingBar");
    let window_title = wide(&settings.application.name);

    unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            window_title.as_ptr(),
            WS_POPUP,
            origin_x,
            origin_y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return Err("CreateWindowExW failed for HyperUI floating bar".to_owned());
        }

        let seed = if settings.theme.wallpaper_adaptive {
            wallpaper_accent_color()
        } else {
            None
        };
        let palette = GlassPalette::from_seed(settings.theme.mode.into(), seed);
        let canvas = GlassCanvas::new(win_w.max(1) as u32, win_h.max(1) as u32);
        let taskbar_guard = TaskbarGuard::new(try_mode);

        let mut host = Box::new(BarHost {
            hwnd,
            settings,
            state,
            layout: initial_layout,
            palette,
            canvas,
            cpu_sampler: CpuSampler::new(),
            origin_x,
            origin_y,
            animating: false,
            last_tick: Instant::now(),
            _taskbar_guard: taskbar_guard,
        });

        host.refresh_platform_data();
        host.relayout_and_present();

        let host_ptr = Box::into_raw(host);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, host_ptr as isize);

        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, TIMER_REFRESH, 2000, None);

        info!(
            try_mode,
            width = win_w,
            height = win_h,
            "HyperUI floating glass bar active"
        );

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Reclaim host state and run TaskbarGuard::drop to guarantee taskbar restoration.
        drop(Box::from_raw(host_ptr));
    }

    Ok(())
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let host_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BarHost;
    if host_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let host = &mut *host_ptr;

    match msg {
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam & 0xFFFF) as i16 as i32,
                y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pt);
            let local = Point::new(pt.x as f32, pt.y as f32);
            if host.layout.is_interactive_point(local) {
                HTCLIENT as LRESULT
            } else {
                if host.state.hovered != BarHit::Empty {
                    host.state.set_hover(BarHit::Empty);
                    host.relayout_and_present();
                    host.ensure_animation_timer();
                }
                HTTRANSPARENT as LRESULT
            }
        }
        WM_MOUSEMOVE => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            let hit = host.layout.hit_test(Point::new(x, y));
            if host.state.hovered != hit {
                host.state.set_hover(hit);
                host.relayout_and_present();
                host.ensure_animation_timer();
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lparam & 0xFFFF) as i16 as f32;
            let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            match host.layout.hit_test(Point::new(x, y)) {
                BarHit::App(idx) => {
                    if let Some(app) = host.state.apps.get(idx) {
                        focus_window(app.handle);
                    }
                    host.state.collapse_pill();
                    host.refresh_platform_data();
                    host.relayout_and_present();
                    host.ensure_animation_timer();
                }
                BarHit::Pill => {
                    host.state.toggle_pill();
                    host.relayout_and_present();
                    host.ensure_animation_timer();
                }
                BarHit::Stats | BarHit::Clock => {
                    host.refresh_platform_data();
                    host.relayout_and_present();
                }
                BarHit::Empty => {}
            }
            0
        }
        WM_RBUTTONUP => {
            DestroyWindow(hwnd);
            0
        }
        WM_TIMER => {
            if wparam == TIMER_ANIMATION {
                let now = Instant::now();
                let dt = now.saturating_duration_since(host.last_tick).as_secs_f64();
                host.last_tick = now;
                host.state.advance_motion(dt);
                host.relayout_and_present();
                host.ensure_animation_timer();
            } else if wparam == TIMER_REFRESH {
                host.refresh_platform_data();
                host.relayout_and_present();
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ANIMATION);
            KillTimer(hwnd, TIMER_REFRESH);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn present_layered(hwnd: HWND, origin_x: i32, origin_y: i32, canvas: &GlassCanvas) {
    let width = canvas.width() as i32;
    let height = canvas.height() as i32;

    unsafe {
        let screen_dc = GetDC(null_mut());
        if screen_dc.is_null() {
            return;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
            return;
        }

        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };

        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !dib.is_null() && !bits.is_null() {
            copy_nonoverlapping(
                canvas.pixels().as_ptr() as *const u8,
                bits as *mut u8,
                canvas.pixels().len() * size_of::<u32>(),
            );

            let old_obj = SelectObject(mem_dc, dib as *mut c_void);
            let pt_dst = POINT {
                x: origin_x,
                y: origin_y,
            };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            UpdateLayeredWindow(
                hwnd,
                screen_dc,
                &pt_dst,
                &size,
                mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );

            SelectObject(mem_dc, old_obj);
            DeleteObject(dib as *mut c_void);
        }

        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
