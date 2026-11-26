//! Tray icon + Russian context menu.

#![allow(non_snake_case)]

use crate::sysapi::wide;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, PostMessageW, SetForegroundWindow, TrackPopupMenu, HMENU,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

// Menu command IDs.
pub const ID_PAUSE: u32 = 1001;
pub const ID_EXIT: u32 = 1002;
pub const ID_DENSITY_BASE: u32 = 1010; // +0 Редкий, +1 Средний, +2 Обильный
pub const ID_SPEED_BASE: u32 = 1020; // +0 Медленно, +1 Обычная, +2 Быстрая
pub const ID_WIND_BASE: u32 = 1030; // +0 Штиль..+3 Буря
pub const ID_SIZE_BASE: u32 = 1040; // +0 Мелкие..+2 Крупные
pub const ID_CRYSTALS: u32 = 1050;
pub const ID_BIG: u32 = 1051;
pub const ID_DRIFTS: u32 = 1052;
pub const ID_DESKTOP_ONLY: u32 = 1053;
pub const ID_FULLSCREEN: u32 = 1054;
pub const ID_AUTOSTART: u32 = 1055;

pub unsafe fn add(hwnd: HWND, icon: *mut core::ffi::c_void, tip: &str) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = 0x8000 + 7; // WM_APP + 7
    nid.hIcon = icon;
    fill_tip(&mut nid.szTip, tip);
    Shell_NotifyIconW(NIM_ADD, &nid);
    nid
}

pub unsafe fn set_tip(nid: &mut NOTIFYICONDATAW, tip: &str) {
    fill_tip(&mut nid.szTip, tip);
    nid.uFlags |= NIF_TIP;
    Shell_NotifyIconW(NIM_MODIFY, nid);
}

pub unsafe fn remove(nid: &NOTIFYICONDATAW) {
    Shell_NotifyIconW(NIM_DELETE, nid);
}

fn fill_tip(dst: &mut [u16; 128], tip: &str) {
    let bytes = wide(tip);
    let n = bytes.len().min(128);
    dst[..n].copy_from_slice(&bytes[..n]);
}

unsafe fn append_item(menu: HMENU, id: u32, text: &str, checked: bool) {
    let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
    AppendMenuW(menu, flags, id as usize, wide(text).as_ptr());
}

unsafe fn append_sep(menu: HMENU) {
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
}

unsafe fn append_submenu(menu: HMENU, title: &str, sub: HMENU) {
    AppendMenuW(menu, MF_STRING | MF_POPUP, sub as usize, wide(title).as_ptr());
}

/// Build and show the menu; returns the chosen command id (0 = dismissed).
pub unsafe fn popup(
    hwnd: HWND,
    paused: bool,
    density_idx: usize,
    speed_idx: usize,
    wind_idx: usize,
    size_idx: usize,
    crystals: bool,
    big: bool,
    drifts: bool,
    desktop_only: bool,
    fullscreen: bool,
    autostart: bool,
) -> u32 {
    let menu = CreatePopupMenu();

    append_item(menu, ID_PAUSE, if paused { "Продолжить" } else { "Пауза" }, paused);
    append_sep(menu);

    let sub = CreatePopupMenu();
    for (i, name) in ["Редкий", "Средний", "Обильный"].iter().enumerate() {
        append_item(sub, ID_DENSITY_BASE + i as u32, name, i == density_idx);
    }
    append_submenu(menu, "Плотность", sub);

    let sub = CreatePopupMenu();
    for (i, name) in ["Медленно", "Обычная", "Быстрая"].iter().enumerate() {
        append_item(sub, ID_SPEED_BASE + i as u32, name, i == speed_idx);
    }
    append_submenu(menu, "Скорость", sub);

    let sub = CreatePopupMenu();
    for (i, name) in ["Штиль", "Слабый", "Свежий", "Буря"].iter().enumerate() {
        append_item(sub, ID_WIND_BASE + i as u32, name, i == wind_idx);
    }
    append_submenu(menu, "Ветер", sub);

    let sub = CreatePopupMenu();
    for (i, name) in ["Мелкие", "Средние", "Крупные"].iter().enumerate() {
        append_item(sub, ID_SIZE_BASE + i as u32, name, i == size_idx);
    }
    append_submenu(menu, "Размер хлопьев", sub);

    append_sep(menu);

    let sub = CreatePopupMenu();
    append_item(sub, ID_CRYSTALS, "Кристаллы", crystals);
    append_item(sub, ID_BIG, "Крупный план", big);
    append_item(sub, ID_DRIFTS, "Сугробы", drifts);
    append_item(sub, ID_DESKTOP_ONLY, "Только на рабочем столе", desktop_only);
    append_item(sub, ID_FULLSCREEN, "Тише в играх", fullscreen);
    append_submenu(menu, "Эффекты", sub);

    append_sep(menu);
    append_item(menu, ID_AUTOSTART, "Автозапуск с Windows", autostart);
    append_sep(menu);
    append_item(menu, ID_EXIT, "Выход", false);

    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    cmd.max(0) as u32
}
