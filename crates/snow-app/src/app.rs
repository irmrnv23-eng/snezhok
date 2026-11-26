//! Overlay window, per-frame rendering, tray wiring, hotkey, visibility rules.

#![allow(non_snake_case)]

use crate::{render, sysapi, tray};
use snow_core::{Config, Density, Engine, FlakeSize, Monitor, Speed, Wind};
use std::cell::RefCell;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC,
    CreateDIBSection, DeleteDC, DeleteObject, DIB_RGB_COLORS, BI_RGB, GetDC, HDC, HGDIOBJ,
    ReleaseDC, SelectObject,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::Shell::NOTIFYICONDATAW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, DestroyWindow, GetMessageW, HICON, HMENU,
    HWND_TOPMOST, IDC_ARROW, IMAGE_ICON, KillTimer, LoadCursorW, LoadIconW, LoadImageW,
    LR_DEFAULTSIZE, MSG, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SetProcessDPIAware, SetTimer, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WM_DESTROY, WM_DISPLAYCHANGE,
    WM_HOTKEY, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, IDI_APPLICATION,
};

const TIMER_ID: usize = 1;
const HOTKEY_ID: i32 = 1;
const CALLBACK_MSG: u32 = 0x8000 + 7; // WM_APP + 7
const FRAME_MS: u32 = 33;

thread_local! {
    static STATE: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub unsafe fn run() {
    SetProcessDPIAware();
    if !sysapi::single_instance() {
        return;
    }

    let cfg = load_config();
    if cfg.autostart {
        sysapi::sync_autostart(true);
    }

    let monitors = sysapi::enumerate_monitors();
    let (vx, vy, vw, vh) = virtual_bounds(&monitors);
    if vw <= 0 || vh <= 0 {
        return;
    }

    // Window class.
    let hinstance = GetModuleHandleW(std::ptr::null());
    let class_name = sysapi::wide("SnezhokOverlay");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = hinstance;
    wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
    wc.lpszClassName = class_name.as_ptr();
    RegisterClassW(&wc);

    // Tray icon: embedded resource, fallback to the stock application icon.
    let icon = LoadImageW(
        hinstance,
        1usize as *const u16,
        IMAGE_ICON as u32,
        0,
        0,
        LR_DEFAULTSIZE,
    );
    let icon: HICON = if icon.is_null() {
        LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
    } else {
        icon as HICON
    };

    let ex_style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
        | WS_EX_TOPMOST;
    let title = sysapi::wide("Снежок");
    let hwnd = CreateWindowExW(
        ex_style,
        class_name.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        vx,
        vy,
        vw,
        vh,
        std::ptr::null_mut(),
        std::ptr::null_mut() as HMENU,
        hinstance,
        std::ptr::null(),
    );
    if hwnd.is_null() {
        return;
    }
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );

    let app = App::new(cfg, monitors, hwnd, icon, vx, vy, vw, vh);
    if !app.has_surface {
        DestroyWindow(hwnd);
        return;
    }
    STATE.with(|s| *s.borrow_mut() = Some(app));

    RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x53); // S
    SetTimer(hwnd, TIMER_ID, FRAME_MS, None);

    // Paint once, then show — avoids a first-frame flash.
    STATE.with(|s| s.borrow_mut().as_mut().unwrap().step_frame());
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);

    let mut msg: MSG = std::mem::zeroed();
    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    // Cleanup.
    UnregisterHotKey(hwnd, HOTKEY_ID);
    STATE.with(|s| {
        if let Some(app) = s.borrow_mut().take() {
            tray::remove(&app.nid);
            drop(app);
        }
    });
}

fn virtual_bounds(monitors: &[Monitor]) -> (i32, i32, i32, i32) {
    let vx0 = monitors.iter().map(|m| m.x).min().unwrap_or(0);
    let vy0 = monitors.iter().map(|m| m.y).min().unwrap_or(0);
    let vx1 = monitors.iter().map(|m| m.x + m.w).max().unwrap_or(0);
    let vy1 = monitors.iter().map(|m| m.y + m.h).max().unwrap_or(0);
    (vx0, vy0, vx1 - vx0, vy1 - vy0)
}

fn load_config() -> Config {
    config_path().map(|p| Config::load(&p)).unwrap_or_default()
}

fn save_config(cfg: &Config) {
    if let Some(p) = config_path() {
        let _ = cfg.save(&p);
    }
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| {
        let mut p = PathBuf::from(d);
        p.push("snezhok");
        p.push("config.json");
        p
    })
}

struct App {
    engine: Engine,
    sprites: render::Sprites,
    cfg: Config,
    hwnd: HWND,
    nid: NOTIFYICONDATAW,
    // Surface.
    screen_dc: HDC,
    mem_dc: HDC,
    bmp: *mut core::ffi::c_void,
    old_bmp: HGDIOBJ,
    pix: *mut u8,
    pix_len: usize,
    has_surface: bool,
    alpha: Vec<u8>,
    bgra: Vec<u8>,
    width: i32,
    height: i32,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    paused: bool,
    visible: bool,
    tick: u32,
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_ID);
            if self.has_surface {
                SelectObject(self.mem_dc, self.old_bmp);
                DeleteObject(self.bmp);
                DeleteDC(self.mem_dc);
                ReleaseDC(std::ptr::null_mut(), self.screen_dc);
            }
        }
    }
}

impl App {
    unsafe fn new(
        cfg: Config,
        monitors: Vec<Monitor>,
        hwnd: HWND,
        icon: HICON,
        vx: i32,
        vy: i32,
        vw: i32,
        vh: i32,
    ) -> Self {
        let engine = Engine::new(2026_11_26, monitors, cfg.clone());
        let sprites = render::Sprites::new();
        let tip = "Снежок — снег на рабочем столе";
        let nid = tray::add(hwnd, icon, tip);
        let mut app = Self {
            engine,
            sprites,
            cfg,
            hwnd,
            nid,
            screen_dc: std::ptr::null_mut(),
            mem_dc: std::ptr::null_mut(),
            bmp: std::ptr::null_mut(),
            old_bmp: std::ptr::null_mut(),
            pix: std::ptr::null_mut(),
            pix_len: 0,
            has_surface: false,
            alpha: Vec::new(),
            bgra: Vec::new(),
            width: vw,
            height: vh,
            vx,
            vy,
            vw,
            vh,
            paused: false,
            visible: false,
            tick: 0,
        };
        app.create_surface();
        app
    }

    unsafe fn create_surface(&mut self) {
        self.screen_dc = GetDC(std::ptr::null_mut());
        if self.screen_dc.is_null() {
            return;
        }
        self.mem_dc = CreateCompatibleDC(self.screen_dc);
        if self.mem_dc.is_null() {
            return;
        }
        let mut bi: BITMAPINFOHEADER = std::mem::zeroed();
        bi.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.biWidth = self.width;
        bi.biHeight = -self.height; // top-down rows
        bi.biPlanes = 1;
        bi.biBitCount = 32;
        bi.biCompression = BI_RGB;
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = bi;
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(
            self.mem_dc,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bmp.is_null() || bits.is_null() {
            return;
        }
        let len = (self.width as usize) * (self.height as usize) * 4;
        self.old_bmp = SelectObject(self.mem_dc, bmp);
        self.bmp = bmp;
        self.pix = bits as *mut u8;
        self.pix_len = len;
        self.alpha = vec![0u8; len / 4];
        self.bgra = vec![0u8; len];
        self.has_surface = true;
    }

    unsafe fn destroy_surface(&mut self) {
        if !self.has_surface {
            return;
        }
        SelectObject(self.mem_dc, self.old_bmp);
        DeleteObject(self.bmp);
        DeleteDC(self.mem_dc);
        ReleaseDC(std::ptr::null_mut(), self.screen_dc);
        self.has_surface = false;
    }

    /// One simulation tick + paint.
    fn step_frame(&mut self) {
        if !self.has_surface {
            return;
        }
        self.engine.step(1.0 / 30.0);
        render::render(
            &self.engine,
            &self.sprites,
            &mut self.alpha,
            self.width,
            self.height,
            self.vx,
            self.vy,
        );
        render::tint_bgra(&self.alpha, &mut self.bgra);
        unsafe {
            let pix = std::slice::from_raw_parts_mut(self.pix, self.pix_len);
            pix.copy_from_slice(&self.bgra);
            let blend_fn = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                self.hwnd,
                self.screen_dc,
                std::ptr::null(),
                std::ptr::null(),
                self.mem_dc,
                std::ptr::null(),
                0 as COLORREF,
                &blend_fn,
                ULW_ALPHA as u32,
            );
        }
    }

    fn wanted_visible(&self) -> bool {
        if self.paused {
            return false;
        }
        unsafe {
            if self.cfg.pause_in_fullscreen && sysapi::foreground_fullscreen() {
                return false;
            }
            if self.cfg.desktop_only && sysapi::foreground_maximized() {
                return false;
            }
        }
        true
    }

    fn apply_visibility(&mut self) {
        let want = self.wanted_visible();
        if want != self.visible {
            self.visible = want;
            unsafe {
                ShowWindow(
                    self.hwnd,
                    if want { SW_SHOWNOACTIVATE } else { SW_HIDE },
                );
            }
        }
    }

    fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        let tip = if self.paused {
            "Снежок (пауза)"
        } else {
            "Снежок — снег на рабочем столе"
        };
        unsafe {
            tray::set_tip(&mut self.nid, tip);
        }
        self.apply_visibility();
    }

    fn periodic_checks(&mut self) {
        // ~once per second: react to games/maximized windows.
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 30 == 0 {
            self.apply_visibility();
        }
    }

    fn rebuild_display(&mut self) {
        let monitors = unsafe { sysapi::enumerate_monitors() };
        if monitors.is_empty() {
            return;
        }
        let (vx, vy, vw, vh) = virtual_bounds(&monitors);
        if vw <= 0 || vh <= 0 {
            return;
        }
        unsafe {
            self.destroy_surface();
            self.vx = vx;
            self.vy = vy;
            self.vw = vw;
            self.vh = vh;
            self.width = vw;
            self.height = vh;
            self.create_surface();
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                vx,
                vy,
                vw,
                vh,
                SWP_NOACTIVATE,
            );
        }
        self.engine.set_monitors(monitors);
        self.step_frame();
    }

    fn handle_command(&mut self, cmd: u32) {
        match cmd {
            tray::ID_PAUSE => self.toggle_pause(),
            tray::ID_EXIT => unsafe {
                DestroyWindow(self.hwnd);
            },
            tray::ID_CRYSTALS => self.cfg.crystals = !self.cfg.crystals,
            tray::ID_BIG => self.cfg.big_flakes = !self.cfg.big_flakes,
            tray::ID_DRIFTS => self.cfg.drifts = !self.cfg.drifts,
            tray::ID_DESKTOP_ONLY => self.cfg.desktop_only = !self.cfg.desktop_only,
            tray::ID_FULLSCREEN => self.cfg.pause_in_fullscreen = !self.cfg.pause_in_fullscreen,
            tray::ID_AUTOSTART => {
                self.cfg.autostart = !self.cfg.autostart;
                sysapi::sync_autostart(self.cfg.autostart);
            }
            c if (tray::ID_DENSITY_BASE..tray::ID_DENSITY_BASE + 3).contains(&c) => {
                self.cfg.density = match c - tray::ID_DENSITY_BASE {
                    0 => Density::Sparse,
                    1 => Density::Normal,
                    _ => Density::Heavy,
                };
            }
            c if (tray::ID_SPEED_BASE..tray::ID_SPEED_BASE + 3).contains(&c) => {
                self.cfg.speed = match c - tray::ID_SPEED_BASE {
                    0 => Speed::Slow,
                    1 => Speed::Normal,
                    _ => Speed::Fast,
                };
            }
            c if (tray::ID_WIND_BASE..tray::ID_WIND_BASE + 4).contains(&c) => {
                self.cfg.wind = match c - tray::ID_WIND_BASE {
                    0 => Wind::Calm,
                    1 => Wind::Light,
                    2 => Wind::Fresh,
                    _ => Wind::Storm,
                };
            }
            c if (tray::ID_SIZE_BASE..tray::ID_SIZE_BASE + 3).contains(&c) => {
                self.cfg.size = match c - tray::ID_SIZE_BASE {
                    0 => FlakeSize::Small,
                    1 => FlakeSize::Medium,
                    _ => FlakeSize::Large,
                };
            }
            _ => {}
        }
        if cmd != tray::ID_PAUSE && cmd != tray::ID_EXIT {
            self.engine.set_config(self.cfg.clone());
            save_config(&self.cfg);
        }
    }

    unsafe fn show_menu(&mut self) -> u32 {
        tray::popup(
            self.hwnd,
            self.paused,
            match self.cfg.density {
                Density::Sparse => 0,
                Density::Normal => 1,
                Density::Heavy => 2,
            },
            match self.cfg.speed {
                Speed::Slow => 0,
                Speed::Normal => 1,
                Speed::Fast => 2,
            },
            match self.cfg.wind {
                Wind::Calm => 0,
                Wind::Light => 1,
                Wind::Fresh => 2,
                Wind::Storm => 3,
            },
            match self.cfg.size {
                FlakeSize::Small => 0,
                FlakeSize::Medium => 1,
                FlakeSize::Large => 2,
            },
            self.cfg.crystals,
            self.cfg.big_flakes,
            self.cfg.drifts,
            self.cfg.desktop_only,
            self.cfg.pause_in_fullscreen,
            self.cfg.autostart,
        )
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam == TIMER_ID => {
            STATE.with(|s| {
                let mut slot = s.borrow_mut();
                let app = slot.as_mut().expect("state missing");
                app.periodic_checks();
                if app.visible {
                    app.step_frame();
                }
            });
            0
        }
        m if m == CALLBACK_MSG => {
            match (lparam & 0xFFFF) as u32 {
                0x0202 => STATE.with(|s| s.borrow_mut().as_mut().unwrap().toggle_pause()), // WM_LBUTTONUP
                0x0204 | 0x007B => {
                    // WM_RBUTTONUP / WM_CONTEXTMENU
                    let cmd = STATE.with(|s| {
                        let mut slot = s.borrow_mut();
                        slot.as_mut().unwrap().show_menu()
                    });
                    if cmd != 0 {
                        STATE.with(|s| s.borrow_mut().as_mut().unwrap().handle_command(cmd));
                    }
                }
                _ => {}
            }
            0
        }
        WM_HOTKEY if wparam as i32 == HOTKEY_ID => {
            STATE.with(|s| s.borrow_mut().as_mut().unwrap().toggle_pause());
            0
        }
        WM_DISPLAYCHANGE => {
            STATE.with(|s| s.borrow_mut().as_mut().unwrap().rebuild_display());
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
