//! Going back to the previous window and pasting with Ctrl+V.

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow};

use crate::clipboard::{self, PasteData};
use crate::window;

/// How long to wait for Ctrl, Shift and V to be released before sending Ctrl+V.
const KEY_RELEASE_WAIT: Duration = Duration::from_millis(500);
/// Other programs read the clipboard when it changes; pasting while one has it open
/// pastes nothing. They get this long to start, and must then leave it free.
const CLIPBOARD_SETTLE: Duration = Duration::from_millis(60);
const CLIPBOARD_WAIT: Duration = Duration::from_millis(400);
const FOCUS_ATTEMPTS: u32 = 10;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Pasted,
    /// On the clipboard, but Ctrl+V could not be sent; the user pastes by hand.
    CopiedOnly,
}

/// Blocks while keys are released, so it runs outside the interface thread.
/// `hide_own` hides our window, before giving the focus back to `target`.
pub fn paste(
    own: HWND,
    target: Option<HWND>,
    data: &PasteData,
    hide_own: impl FnOnce(),
) -> Result<Outcome, String> {
    clipboard::write(own, data)?;
    let written = Instant::now();

    let Some(target) = target.filter(|t| unsafe { IsWindow(Some(*t)) }.as_bool()) else {
        return Ok(Outcome::CopiedOnly);
    };
    if blocks_input(target) {
        return Ok(Outcome::CopiedOnly);
    }

    hide_own();
    if !bring_to_front(target) {
        return Ok(Outcome::CopiedOnly);
    }
    wait_for_key_release();
    wait_for_clipboard(written);
    // The user may have switched windows while the keys were still down.
    if unsafe { GetForegroundWindow() } != target {
        return Ok(Outcome::CopiedOnly);
    }
    Ok(if send_ctrl_v() { Outcome::Pasted } else { Outcome::CopiedOnly })
}

/// Confirms the previous window is active before typing into it.
fn bring_to_front(target: HWND) -> bool {
    for _ in 0..FOCUS_ATTEMPTS {
        if window::bring_to_front(target) {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

fn wait_for_key_release() {
    let deadline = Instant::now() + KEY_RELEASE_WAIT;
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    while Instant::now() < deadline && (down(VK_CONTROL) || down(VK_SHIFT) || down(VK_V)) {
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_clipboard(written: Instant) {
    thread::sleep(CLIPBOARD_SETTLE.saturating_sub(written.elapsed()));
    while written.elapsed() < CLIPBOARD_WAIT && clipboard::is_busy() {
        thread::sleep(Duration::from_millis(5));
    }
}

fn send_ctrl_v() -> bool {
    let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } },
    };
    let inputs = [
        key(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) == inputs.len() as u32 }
}

/// Windows hides the keyboard of a program running as administrator from one that is
/// not, and refuses the keys sent to it.
pub fn blocks_input(target: HWND) -> bool {
    is_elevated(target_process(target)) && !is_elevated(Some(unsafe { GetCurrentProcess() }))
}

/// Process handle of the window's owner; the caller's `is_elevated` closes it.
fn target_process(window: HWND) -> Option<HANDLE> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()
    }
}

/// A process whose token cannot be read is treated as elevated: that is the usual reason.
fn is_elevated(process: Option<HANDLE>) -> bool {
    let Some(process) = process else { return true };
    unsafe {
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0;
        let read = opened.is_ok()
            && GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut len,
            )
            .is_ok();
        if opened.is_ok() {
            let _ = CloseHandle(token);
        }
        // The pseudo-handle from GetCurrentProcess must not be closed.
        if process != GetCurrentProcess() {
            let _ = CloseHandle(process);
        }
        !read || elevation.TokenIsElevated != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_elevation_can_be_read() {
        // Whatever the answer, reading our own token must work and not panic.
        let _ = is_elevated(Some(unsafe { GetCurrentProcess() }));
        assert!(is_elevated(None), "unknown counts as elevated");
    }
}
