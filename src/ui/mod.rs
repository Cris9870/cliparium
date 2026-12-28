//! The interface: native windows drawn with Direct2D. `panel` decides what happens,
//! `paint` draws it and `main_window` connects both to Windows.

pub mod color;
pub mod drawers;
pub mod format;
pub mod geometry;
mod keys;
pub(crate) mod main_window;
pub mod months;
pub mod paint;
pub mod panel;
pub mod render;
pub(crate) mod settings_window;
pub mod svg;
pub mod theme;
pub mod thumbs;
pub(crate) mod tray;

use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET,
    DEFAULT_PITCH, HFONT, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::core::{PCWSTR, w};

/// The app icon in `resources/cliparium.rc`.
// Windows takes small numbers in place of a name.
#[allow(clippy::manual_dangling_ptr)]
pub(crate) const ICON_ID: PCWSTR = PCWSTR(1 as *const u16);

pub(crate) fn instance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.map(Into::into).unwrap_or_default()
}

/// Logical pixels to real pixels.
pub(crate) fn scale(value: f32, dpi: u32) -> i32 {
    (value * dpi as f32 / 96.0).round() as i32
}

/// Lets the native controls (search box, settings) use Onest, only inside this process.
pub(crate) fn load_control_fonts() {
    for data in [render::ONEST_REGULAR, render::ONEST_MEDIUM, render::ONEST_BOLD] {
        let count = 0u32;
        unsafe { AddFontMemResourceEx(data.as_ptr().cast(), data.len() as u32, None, &count) };
    }
}

/// Onest for a native control.
pub(crate) fn control_font(size: f32, medium: bool, dpi: u32) -> HFONT {
    let (face, weight) = if medium { (w!("Onest Medium"), 500) } else { (w!("Onest"), 400) };
    unsafe {
        CreateFontW(
            -scale(size, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH.0 as u32,
            face,
        )
    }
}

/// `0xRRGGBB` to the order GDI uses.
pub(crate) fn colorref(color: drawers::Rgb) -> windows::Win32::Foundation::COLORREF {
    windows::Win32::Foundation::COLORREF((color & 0xff) << 16 | (color & 0xff00) | color >> 16)
}
