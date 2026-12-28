//! Keyboard for the main window while another program keeps the focus.
//!
//! Address bars, file renaming and similar boxes close as soon as they lose the
//! focus, so our window opens without taking it. A keyboard hook, installed only
//! while the window is open, takes the keys that are for us; the rest go on.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::{instance, main_window};
use crate::hotkey::Shortcut;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
    pub caps: bool,
}

thread_local! {
    static HOOK: Cell<HHOOK> = const { Cell::new(HHOOK(std::ptr::null_mut())) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SHORTCUT: Cell<Option<Shortcut>> = const { Cell::new(None) };
    /// Keys taken and not released yet: the other program must not see their release.
    static HELD: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// Starts taking keys. `shortcut` is let through, so it still closes the window.
pub fn start(shortcut: Option<Shortcut>) -> bool {
    SHORTCUT.set(shortcut);
    if HOOK.get().is_invalid() {
        HELD.with_borrow_mut(Vec::clear);
        match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(instance()), 0) } {
            Ok(handle) => HOOK.set(handle),
            Err(_) => return false,
        }
    }
    ACTIVE.set(true);
    true
}

/// Stops taking keys. The hook goes away once the keys still held are released.
pub fn stop() {
    ACTIVE.set(false);
    if HELD.with_borrow(Vec::is_empty) {
        remove();
    }
}

/// Removes the hook unless the window is open.
pub fn remove() {
    if !ACTIVE.get() {
        let hook = HOOK.replace(HHOOK::default());
        if !hook.is_invalid() {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
    }
}

fn modifiers() -> Modifiers {
    let down = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
    Modifiers {
        shift: down(VK_SHIFT),
        ctrl: down(VK_CONTROL),
        alt: down(VK_MENU),
        win: down(VK_LWIN) || down(VK_RWIN),
        caps: unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0,
    }
}

/// Whether a key is for our window. Windows keeps its own (volume, Alt+Tab, Win+…).
fn is_ours(key: VIRTUAL_KEY, m: Modifiers, shortcut: Option<Shortcut>) -> bool {
    let pressed = [(m.ctrl, MOD_CONTROL), (m.alt, MOD_ALT), (m.shift, MOD_SHIFT), (m.win, MOD_WIN)]
        .iter()
        .filter(|(down, _)| *down)
        .fold(0, |all, (_, flag)| all | flag.0);
    if shortcut.is_some_and(|s| s.key == key && s.modifiers.0 & 0xf == pressed) {
        return false;
    }
    match key {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU
        | VK_RMENU | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK | VK_SCROLL | VK_SNAPSHOT => false,
        // Browser, volume and media keys.
        k if (VK_BROWSER_BACK.0..=VK_LAUNCH_APP2.0).contains(&k.0) => false,
        VK_TAB | VK_ESCAPE if m.alt => false,
        VK_ESCAPE if m.ctrl => false,
        _ => !m.win,
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taken = code == HC_ACTION as i32 && take(unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) });
    if taken { LRESULT(1) } else { unsafe { CallNextHookEx(None, code, wparam, lparam) } }
}

fn take(event: &KBDLLHOOKSTRUCT) -> bool {
    let vk = event.vkCode;
    let held = HELD.with_borrow(|h| h.contains(&vk));
    if event.flags.contains(LLKHF_UP) {
        HELD.with_borrow_mut(|h| h.retain(|k| *k != vk));
        if !ACTIVE.get() && HELD.with_borrow(Vec::is_empty) {
            main_window::post(main_window::MSG_KEYS_RELEASED, 0, 0);
        }
        return held;
    }
    if !ACTIVE.get() {
        // Enter still down after choosing: its repetitions are not for the other program.
        return held;
    }
    let m = modifiers();
    if !is_ours(VIRTUAL_KEY(vk as u16), m, SHORTCUT.get()) {
        return false;
    }
    if !held {
        HELD.with_borrow_mut(|h| h.push(vk));
    }
    let bits = [m.shift, m.ctrl, m.alt, m.caps].iter().rev().fold(0, |all, on| all << 1 | *on as usize);
    let extended = event.flags.contains(LLKHF_EXTENDED) as isize;
    // Handled later: a hook must answer at once.
    main_window::post(
        main_window::MSG_KEY,
        vk as usize | bits << 16,
        1 | (event.scanCode as isize) << 16 | if vk == VK_PACKET.0 as u32 { 0 } else { extended << 24 },
    );
    true
}

/// Undoes the packing of `take`.
pub fn unpack(wparam: WPARAM) -> (VIRTUAL_KEY, Modifiers) {
    let on = |bit: usize| wparam.0 >> (16 + bit) & 1 != 0;
    (
        VIRTUAL_KEY(wparam.0 as u16),
        Modifiers { shift: on(0), ctrl: on(1), alt: on(2), caps: on(3), win: false },
    )
}

/// Sets which keys this thread believes are down, for `TranslateMessage` and `GetKeyState`.
pub fn set_state(m: Modifiers) {
    let mut state = [0u8; 256];
    for (on, key) in [(m.shift, VK_SHIFT), (m.ctrl, VK_CONTROL), (m.alt, VK_MENU)] {
        state[key.0 as usize] = if on { 0x80 } else { 0 };
    }
    state[VK_CAPITAL.0 as usize] = m.caps as u8;
    let _ = unsafe { SetKeyboardState(&state) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers { shift: false, ctrl: false, alt: false, win: false, caps: false };

    #[test]
    fn typing_and_commands_are_ours() {
        let ctrl = Modifiers { ctrl: true, ..NONE };
        let alt_gr = Modifiers { ctrl: true, alt: true, ..NONE };
        assert!(is_ours(VK_A, NONE, None));
        assert!(is_ours(VK_RETURN, NONE, None));
        assert!(is_ours(VK_ESCAPE, NONE, None));
        assert!(is_ours(VK_W, ctrl, None), "must not close a tab of the other program");
        assert!(is_ours(VK_Q, alt_gr, None), "@ on Spanish keyboards");
        assert!(is_ours(VK_F4, Modifiers { alt: true, ..NONE }, None), "must not close the other program");
    }

    #[test]
    fn windows_keeps_its_keys() {
        let alt = Modifiers { alt: true, ..NONE };
        let win = Modifiers { win: true, ..NONE };
        assert!(!is_ours(VK_TAB, alt, None));
        assert!(!is_ours(VK_D, win, None));
        assert!(!is_ours(VK_LSHIFT, NONE, None));
        assert!(!is_ours(VK_VOLUME_UP, NONE, None));
        assert!(!is_ours(VK_SNAPSHOT, NONE, None));
    }

    #[test]
    fn the_shortcut_goes_through() {
        let shortcut = Shortcut::parse("Ctrl+Shift+KeyV");
        let both = Modifiers { ctrl: true, shift: true, ..NONE };
        assert!(!is_ours(VK_V, both, shortcut));
        assert!(is_ours(VK_V, Modifiers { ctrl: true, ..NONE }, shortcut));
    }
}
