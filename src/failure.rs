//! The program must never end without a word: a release build has no console, and
//! `lib::no_crash_reports` turns off the messages of Windows. These say where it
//! failed, never what was being handled: that could be a copied text.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
use windows::core::PCWSTR;

use crate::lang::text;

pub fn report_all() {
    std::panic::set_hook(Box::new(|info| {
        // Without the message of the panic, which may quote a copied text.
        report(&info.location().map_or(String::new(), |at| format!("{}:{}", at.file(), at.line())));
    }));
    unsafe { SetUnhandledExceptionFilter(Some(crashed)) };
    // Development only: to see these messages.
    #[cfg(debug_assertions)]
    match std::env::var("CLIPARIUM_FAIL").as_deref() {
        Ok("panic") => panic!("secret"),
        Ok("crash") => unsafe { std::ptr::dangling::<[u8; 8]>().read_volatile(); },
        _ => {}
    }
}

fn report(place: &str) {
    static REPORTED: AtomicBool = AtomicBool::new(false);
    if !REPORTED.swap(true, Ordering::Relaxed) {
        let place = format!("{} · {place}", env!("CARGO_PKG_VERSION"));
        crate::message_box(&(text().crashed)(&place), MB_OK | MB_ICONERROR);
    }
}

/// Failures that Rust does not see, such as a wrong address or an instruction that
/// the processor does not have.
unsafe extern "system" fn crashed(info: *const EXCEPTION_POINTERS) -> i32 {
    const EXCEPTION_EXECUTE_HANDLER: i32 = 1;
    let record = unsafe { &*(*info).ExceptionRecord };
    let (module, offset) = module_of(record.ExceptionAddress);
    report(&format!("{:08X} · {module}+{offset:X}", record.ExceptionCode.0));
    // Ends the program, without a report of Windows.
    EXCEPTION_EXECUTE_HANDLER
}

/// File name of the module that contains `address`, and where inside it.
fn module_of(address: *const c_void) -> (String, usize) {
    let mut module = HMODULE::default();
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    let mut path = [0u16; 512];
    unsafe {
        let _ = GetModuleHandleExW(flags, PCWSTR(address.cast()), &mut module);
        if module.is_invalid() {
            return ("?".into(), address as usize);
        }
        let len = GetModuleFileNameW(Some(module), &mut path) as usize;
        let path = String::from_utf16_lossy(&path[..len]);
        let name = path.rsplit('\\').next().unwrap_or_default();
        (name.to_string(), address as usize - module.0 as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_gives_its_module_and_no_folder() {
        let (name, offset) = module_of(module_of as *const c_void);
        assert!(name.ends_with(".exe") && !name.contains(['\\', '/']), "{name}");
        assert!(offset > 0 && offset < 1 << 32);
        assert_eq!(module_of(std::ptr::null()).0, "?");
    }
}
