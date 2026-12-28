//! Where the main window opens and how the focus moves between windows.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GUITHREADINFO, GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, SetForegroundWindow, WS_CAPTION, WindowFromPoint,
};

/// Space between the text cursor (or the mouse) and the window, in logical pixels.
const GAP: f64 = 4.0;

/// The window a paste should go back to: the active one, unless it is ours or part of Windows.
pub fn paste_target() -> Option<HWND> {
    unsafe {
        let foreground = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(foreground, Some(&mut pid));
        (!foreground.is_invalid() && pid != std::process::id() && !is_shell(foreground)).then_some(foreground)
    }
}

/// Position and size in real pixels for a window of `width` × `height` logical pixels:
/// next to the text cursor if the program reports it, otherwise next to the mouse;
/// always whole inside the work area of that monitor, at that monitor's scale.
pub fn place(previous: Option<HWND>, width: f64, height: f64) -> Option<RECT> {
    let anchor = previous.and_then(caret_rect).unwrap_or_else(cursor_rect);
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: anchor.left, y: anchor.bottom }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let (mut dpi_x, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let px = |v: f64| (v * dpi_x as f64 / 96.0).round() as i32;
        let (w, h) = (px(width), px(height));
        let (x, y) = placement(anchor, info.rcWork, (w, h), px(GAP));
        Some(RECT { left: x, top: y, right: x + w, bottom: y + h })
    }
}

/// Makes `hwnd` the foreground window and reports whether it is. Windows may refuse
/// `SetForegroundWindow` (foreground lock); joining the input of the current foreground
/// thread for a moment lets the request through.
pub fn bring_to_front(hwnd: HWND) -> bool {
    unsafe {
        if GetForegroundWindow() == hwnd {
            return true;
        }
        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() == hwnd {
            return true;
        }
        let foreground_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let own_thread = GetCurrentThreadId();
        if foreground_thread != 0
            && foreground_thread != own_thread
            && AttachThreadInput(own_thread, foreground_thread, true).as_bool()
        {
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = AttachThreadInput(own_thread, foreground_thread, false);
        }
        GetForegroundWindow() == hwnd
    }
}

/// Games and videos that take the whole screen, without a title bar.
pub fn is_full_screen(hwnd: HWND) -> bool {
    unsafe {
        let mut area = RECT::default();
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let known = GetWindowRect(hwnd, &mut area).is_ok() && GetMonitorInfoW(monitor, &mut info).as_bool();
        let screen = info.rcMonitor;
        let titled = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        known
            && !titled
            && area.left <= screen.left
            && area.top <= screen.top
            && area.right >= screen.right
            && area.bottom >= screen.bottom
    }
}

/// Whether the mouse is over a window of this program.
pub fn mouse_over_own() -> bool {
    let mut point = POINT::default();
    let mut pid = 0;
    unsafe {
        let _ = GetCursorPos(&mut point);
        GetWindowThreadProcessId(WindowFromPoint(point), Some(&mut pid));
    }
    pid == std::process::id()
}

/// Taskbar, tray overflow and desktop: places to open from, not to paste into.
fn is_shell(hwnd: HWND) -> bool {
    const SHELL: &[&str] = &[
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "Progman",
        "WorkerW",
    ];
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buf[..len]);
    SHELL.contains(&class.as_str())
}

/// Below the anchor, or above it when there is no room below; clamped to `work`.
fn placement(anchor: RECT, work: RECT, (w, h): (i32, i32), gap: i32) -> (i32, i32) {
    let mut y = anchor.bottom + gap;
    if y + h > work.bottom {
        y = anchor.top - gap - h;
    }
    let x = anchor.left.min(work.right - w).max(work.left);
    let y = y.min(work.bottom - h).max(work.top);
    (x, y)
}

fn caret_rect(window: HWND) -> Option<RECT> {
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let caret = info.rcCaret;
        if info.hwndCaret.is_invalid() || caret.bottom <= caret.top {
            return None;
        }
        let mut top_left = POINT { x: caret.left, y: caret.top };
        let mut bottom_right = POINT { x: caret.right, y: caret.bottom };
        if !ClientToScreen(info.hwndCaret, &mut top_left).as_bool()
            || !ClientToScreen(info.hwndCaret, &mut bottom_right).as_bool()
        {
            return None;
        }
        Some(RECT { left: top_left.x, top: top_left.y, right: bottom_right.x, bottom: bottom_right.y })
    }
}

fn cursor_rect() -> RECT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
    const SIZE: (i32, i32) = (366, 510);

    fn at(x: i32, y: i32, height: i32) -> RECT {
        RECT { left: x, top: y, right: x + 2, bottom: y + height }
    }

    #[test]
    fn below_the_caret_when_it_fits() {
        assert_eq!(placement(at(100, 200, 20), WORK, SIZE, 4), (100, 224));
    }

    #[test]
    fn above_the_caret_near_the_bottom() {
        assert_eq!(placement(at(100, 900, 20), WORK, SIZE, 4), (100, 900 - 4 - 510));
    }

    #[test]
    fn pulled_inside_the_right_edge() {
        assert_eq!(placement(at(1900, 100, 20), WORK, SIZE, 4).0, 1920 - 366);
    }

    #[test]
    fn second_monitor_on_the_left_with_taskbar_on_top() {
        let work = RECT { left: -1280, top: 40, right: 0, bottom: 1024 };
        assert_eq!(placement(at(-1300, 10, 0), work, SIZE, 4), (-1280, 40));
    }

    #[test]
    fn work_area_smaller_than_window_keeps_top_left_visible() {
        let small = RECT { left: 0, top: 0, right: 300, bottom: 400 };
        assert_eq!(placement(at(50, 50, 20), small, SIZE, 4), (0, 0));
    }
}
