//! Starting with Windows, through the `Run` key of the current user.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_BINARY, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Where the Task Manager notes the programs the user switched off.
const APPROVED: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
/// The installer updates this value and the uninstaller removes it (installer/cliparium.nsi).
const NAME: PCWSTR = w!("Cliparium");
/// The name of the app before 0.5.0.
const OLD_NAME: PCWSTR = w!("Cajones");
/// Started by Windows and not by the user: nothing is shown.
pub const HIDDEN: &str = "--hidden";

pub fn is_enabled() -> bool {
    is_set(NAME)
}

pub fn set(enabled: bool) -> Result<(), String> {
    set_value(NAME, enabled).ok_or_else(|| crate::lang::text().autostart_failed.to_string())
}

/// After updating from Cajones: starting with Windows stays as the user had it.
pub fn keep_from_old_name() {
    if !cfg!(debug_assertions) {
        move_value(OLD_NAME, NAME);
    }
}

fn move_value(old: PCWSTR, new: PCWSTR) {
    let exists =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, old, RRF_RT_REG_SZ, None, None, None) } == ERROR_SUCCESS;
    // Without the new value in place, the old one still starts the app (the installer points it here).
    if exists && (!is_set(old) || set_value(new, true).is_some()) {
        let _ = set_value(old, false);
    }
}

fn is_set(name: PCWSTR) -> bool {
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, RUN, name, RRF_RT_REG_SZ, None, None, None) != ERROR_SUCCESS {
            return false;
        }
        let mut state = [0u8; 12];
        let mut len = state.len() as u32;
        let read = RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            name,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut len),
        );
        // An odd first byte means switched off.
        read != ERROR_SUCCESS || state[0] % 2 == 0
    }
}

fn set_value(name: PCWSTR, enabled: bool) -> Option<()> {
    unsafe {
        if !enabled {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, name);
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, name);
            return (!is_set(name)).then_some(());
        }
        let command = HSTRING::from(format!("\"{}\" {HIDDEN}", std::env::current_exe().ok()?.display()));
        let bytes = (command.len() as u32 + 1) * 2;
        let written =
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, name, REG_SZ.0, Some(command.as_ptr().cast()), bytes);
        let approved = [2u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            name,
            REG_BINARY.0,
            Some(approved.as_ptr().cast()),
            approved.len() as u32,
        );
        (written == ERROR_SUCCESS).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With its own name, so the real setting is not touched.
    #[test]
    fn switches_on_and_off() {
        let name = w!("Cliparium prueba automática");
        assert!(!is_set(name));
        set_value(name, true).unwrap();
        assert!(is_set(name));
        set_value(name, false).unwrap();
        assert!(!is_set(name));
    }

    #[test]
    fn the_old_name_hands_over() {
        let (old, new) = (w!("Cliparium prueba vieja"), w!("Cliparium prueba nueva"));
        move_value(old, new);
        assert!(!is_set(new), "nothing to hand over");
        set_value(old, true).unwrap();
        move_value(old, new);
        assert!(!is_set(old) && is_set(new));
        set_value(new, false).unwrap();
    }
}
