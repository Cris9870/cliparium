//! Only one Cliparium runs at a time: a second start wakes the first one and quits.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW,
};
use windows::core::{PCWSTR, w};

/// Keeps the name from before 0.5.0, so an old copy and this one never share the history.
/// Development builds can run next to the installed app without waking it.
const MUTEX: PCWSTR =
    if cfg!(debug_assertions) { w!("Local\\com.cajones.app-dev") } else { w!("Local\\com.cajones.app") };

/// Released by Windows when the process ends.
pub struct Instance(#[allow(dead_code)] HANDLE);

pub fn acquire() -> Option<Instance> {
    unsafe {
        match CreateMutexW(None, false, MUTEX) {
            Ok(handle) if GetLastError() != ERROR_ALREADY_EXISTS => Some(Instance(handle)),
            _ => None,
        }
    }
}

/// Posts `message` to the main window (class `class`) of the running instance.
/// False if it has no window.
pub fn wake(class: PCWSTR, message: u32) -> bool {
    // The other one may still be starting.
    for _ in 0..40 {
        if let Ok(window) = unsafe { FindWindowW(class, None) } {
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0));
            }
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}
