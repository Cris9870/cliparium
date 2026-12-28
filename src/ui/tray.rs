//! Tray icon and its menu: Abrir, Pausar captura, Borrar lo último copiado,
//! Ajustes, Salir. While capture is paused the icon turns grey.

use std::cell::Cell;
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Controls::LoadIconMetric;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

use image::RgbaImage;

use super::{ICON_ID, instance, main_window};
use crate::clipboard::image::{decode_png, encode_png};
use crate::lang::text;

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
static ICON_FILE: &[u8] = include_bytes!("../../icons/icon.ico");

thread_local! {
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static PAUSED_ICON: Cell<HICON> = const { Cell::new(HICON(std::ptr::null_mut())) };
}

/// The taskbar sends this when it starts again (Explorer was restarted).
pub fn is_taskbar_created(message: u32) -> bool {
    message != 0 && message == TASKBAR_CREATED.get()
}

fn paused() -> bool {
    main_window::app().is_some_and(|app| app.paused.load(Ordering::Relaxed))
}

fn data(window: HWND) -> NOTIFYICONDATAW {
    let paused = paused();
    let tip = if paused { text().tray_paused } else { "Cliparium" };
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: main_window::MSG_TRAY,
        hIcon: if paused { paused_icon() } else { normal_icon() },
        Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
        ..Default::default()
    };
    for (to, from) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
        *to = from;
    }
    data
}

pub fn add(window: HWND) {
    if TASKBAR_CREATED.get() == 0 {
        TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    }
    let data = data(window);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
}

pub fn remove(window: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window)) };
}

fn normal_icon() -> HICON {
    thread_local!(static ICON: Cell<HICON> = const { Cell::new(HICON(std::ptr::null_mut())) });
    if ICON.get().is_invalid() {
        let icon = unsafe { LoadIconMetric(Some(instance()), ICON_ID, windows::Win32::UI::Controls::LIM_SMALL) };
        ICON.set(icon.unwrap_or_default());
    }
    ICON.get()
}

/// The picture of the icon for `size` pixels, or the next larger one. They are
/// PNG files inside the .ico (see `icons/make_icon.py`), from small to large.
fn icon_picture(size: i32) -> Option<RgbaImage> {
    let number = |at: usize| u32::from_le_bytes(ICON_FILE[at..at + 4].try_into().unwrap()) as usize;
    let count = usize::from(ICON_FILE[4]);
    // Width 0 means 256.
    let width = |entry: usize| (i32::from(ICON_FILE[entry]) + 255) % 256 + 1;
    let entry = (0..count).map(|i| 6 + 16 * i).find(|&entry| width(entry) >= size)?;
    let start = number(entry + 12);
    decode_png(&ICON_FILE[start..start + number(entry + 8)])
}

/// Middle greys, which are seen on light and dark taskbars.
fn without_color(image: &mut RgbaImage) {
    for p in image.pixels_mut() {
        let [r, g, b, a] = p.0.map(u32::from);
        let grey = (96 + (r * 30 + g * 59 + b * 11) * 3 / 1000) as u8;
        p.0 = [grey, grey, grey, a as u8];
    }
}

/// The same icon in grey, so a paused capture is visible at a glance.
fn paused_icon() -> HICON {
    if PAUSED_ICON.get().is_invalid()
        && let Some(mut image) = icon_picture(unsafe { GetSystemMetrics(SM_CXSMICON) })
    {
        without_color(&mut image);
        let png = encode_png(&image).unwrap_or_default();
        // Icons can be PNG files since Windows Vista.
        let icon = unsafe { CreateIconFromResourceEx(&png, true, 0x0003_0000, 0, 0, LR_DEFAULTCOLOR) };
        PAUSED_ICON.set(icon.unwrap_or_default());
    }
    PAUSED_ICON.get()
}

pub fn on_message(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    match (lparam.0 & 0xffff) as u32 {
        NIN_SELECT | NIN_KEYSELECT => main_window::toggle_from_tray(),
        WM_CONTEXTMENU => {
            let at = POINT { x: wparam.0 as i16 as i32, y: (wparam.0 >> 16) as i16 as i32 };
            menu(window, at);
        }
        _ => {}
    }
}

fn menu(window: HWND, at: POINT) {
    const OPEN: usize = 1;
    const PAUSE: usize = 2;
    const DELETE_LAST: usize = 3;
    const SETTINGS: usize = 4;
    const QUIT: usize = 5;
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let check = if paused() { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING, OPEN, &HSTRING::from(text().tray_open));
        let _ = AppendMenuW(menu, MF_STRING | check, PAUSE, &HSTRING::from(text().tray_pause));
        let _ = AppendMenuW(menu, MF_STRING, DELETE_LAST, &HSTRING::from(text().tray_delete_last));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, SETTINGS, &HSTRING::from(text().tray_settings));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT, &HSTRING::from(text().tray_quit));
        // Without this the menu would stay open when clicking elsewhere.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN, at.x, at.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    };
    let Some(app) = main_window::app() else { return };
    match chosen {
        OPEN => main_window::show(),
        PAUSE => {
            app.paused.fetch_xor(true, Ordering::Relaxed);
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data(window)) };
        }
        DELETE_LAST => app.delete_latest(),
        SETTINGS => main_window::open_settings(),
        QUIT => main_window::quit(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paused_icon_has_the_size_of_the_tray_and_no_color() {
        for (wanted, found) in [(16, 16), (20, 20), (24, 24), (28, 32), (32, 32), (48, 48), (256, 256)] {
            let mut image = icon_picture(wanted).unwrap();
            assert_eq!(image.dimensions(), (found, found));
            without_color(&mut image);
            assert!(image.pixels().any(|p| p.0[3] == 255));
            assert!(image.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]));
        }
        assert!(icon_picture(300).is_none());
    }
}
