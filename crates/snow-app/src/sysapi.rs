//! Thin wrappers over the WinAPI pieces Snezhok needs.

#![allow(non_snake_case)]

use snow_core::Monitor;
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MonitorFromWindow, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    RegSetValueExW, REG_SZ,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, IsZoomed};

pub type Hkey = windows_sys::Win32::System::Registry::HKEY;

/// UTF-16 with trailing zero, the lingua franca of WinAPI strings.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// True when this is the first Snezhok instance.
pub unsafe fn single_instance() -> bool {
    let name = wide("Local\\Snezhok.SingleInstance");
    let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    if h.is_null() {
        // Could not create the mutex at all; better to run than to bail.
        return true;
    }
    GetLastError() != ERROR_ALREADY_EXISTS
}

unsafe extern "system" fn enum_proc(
    _hdc: HDC,
    hmon: HMONITOR,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> i32 {
    let out = &mut *(lparam as usize as *mut Vec<Monitor>);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(hmon, &mut mi) != 0 {
        let r = mi.rcMonitor;
        out.push(Monitor {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        });
    }
    1
}

/// All active monitors, in virtual-screen coordinates.
pub unsafe fn enumerate_monitors() -> Vec<Monitor> {
    let mut out: Vec<Monitor> = Vec::new();
    EnumDisplayMonitors(
        std::ptr::null_mut(),
        std::ptr::null(),
        Some(enum_proc),
        &mut out as *mut _ as isize,
    );
    out
}

/// A fullscreen window (game, video player) covers ~the whole monitor?
pub unsafe fn foreground_fullscreen() -> bool {
    let hwnd = GetForegroundWindow();
    if hwnd.is_null() {
        return false;
    }
    let mut wr = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if GetWindowRect(hwnd, &mut wr) == 0 {
        return false;
    }
    let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(hmon, &mut mi) == 0 {
        return false;
    }
    let m = mi.rcMonitor;
    let wa = (wr.right - wr.left) as f64 * (wr.bottom - wr.top) as f64;
    let ma = (m.right - m.left) as f64 * (m.bottom - m.top) as f64;
    ma > 0.0 && wa / ma >= 0.95
}

/// Foreground window is maximized («снег только на рабочем столе»).
pub unsafe fn foreground_maximized() -> bool {
    IsZoomed(GetForegroundWindow()) != 0
}

/// Path of the current exe (for the autostart Run key).
pub fn exe_path() -> Option<String> {
    unsafe {
        let mut buf = [0u16; 1024];
        let n = GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32);
        if n == 0 || n as usize >= buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// Add/remove `HKCU\...\Run\Snezhok`.
pub fn set_autostart(enable: bool, exe: &str) -> bool {
    unsafe {
        let sub = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let mut hkey: Hkey = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ | KEY_WRITE, &mut hkey) != 0
        {
            return false;
        }
        let name = wide("Snezhok");
        let ok = if enable {
            let val = wide(&format!("\"{exe}\""));
            RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                val.as_ptr() as *const u8,
                (val.len() * 2) as u32,
            ) == 0
        } else {
            RegDeleteValueW(hkey, name.as_ptr()) == 0
        };
        RegCloseKey(hkey);
        ok
    }
}

/// Make the registry agree with the config at startup.
pub fn sync_autostart(enabled: bool) {
    if let Some(p) = exe_path() {
        let _ = set_autostart(enabled, &p);
    }
}
