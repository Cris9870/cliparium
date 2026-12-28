//! Which program a copy came from.

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::lang;

/// The process that owns the clipboard, or else the one with the active window.
pub fn clipboard_source_pid() -> Option<u32> {
    let owner = unsafe { GetClipboardOwner() }.ok().filter(|h| !h.is_invalid());
    owner
        .and_then(window_pid)
        .or_else(|| window_pid(unsafe { GetForegroundWindow() }))
}

fn window_pid(hwnd: HWND) -> Option<u32> {
    if hwnd.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

pub fn process_path(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let result =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        result.ok()?;
        Some(PathBuf::from(std::ffi::OsString::from_wide(&buf[..len as usize])))
    }
}

pub fn exe_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Readable program names ("Visual Studio Code" for Code.exe), cached per path.
#[derive(Default)]
pub struct NameCache(HashMap<PathBuf, String>);

impl NameCache {
    pub fn get(&mut self, path: &Path) -> String {
        self.0
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                file_description(path).unwrap_or_else(|| {
                    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
                })
            })
            .clone()
    }
}

fn file_description(path: &Path) -> Option<String> {
    let path = HSTRING::from(path.as_os_str());
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let block = data.as_ptr().cast::<c_void>();

        let mut languages = vec![(0x0409u16, 0x04b0u16)];
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(block, windows::core::w!("\\VarFileInfo\\Translation"), &mut ptr, &mut len)
            .as_bool()
        {
            let pairs = std::slice::from_raw_parts(ptr.cast::<(u16, u16)>(), len as usize / 4);
            languages.splice(0..0, pairs.iter().copied());
        }
        for (lang, codepage) in languages {
            for field in ["FileDescription", "ProductName"] {
                let sub = HSTRING::from(format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\{field}"));
                if VerQueryValueW(block, PCWSTR(sub.as_ptr()), &mut ptr, &mut len).as_bool() && len > 1 {
                    let chars = std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize);
                    let value = String::from_utf16_lossy(chars).trim_end_matches('\0').trim().to_string();
                    if !value.is_empty() {
                        return Some(value);
                    }
                }
            }
        }
        None
    }
}

const SCREENSHOT_TOOLS: &[&str] = &["snippingtool.exe", "screenclippinghost.exe", "screensketch.exe"];
const DESIGN_TOOLS: &[&str] = &["figma.exe", "photoshop.exe"];
const BROWSERS: &[&str] = &[
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe",
];

/// What an image probably is: its position in `Texts::image_kinds`.
fn image_kind(exe: Option<&str>) -> usize {
    let exe = exe.unwrap_or_default().to_lowercase();
    if SCREENSHOT_TOOLS.contains(&exe.as_str()) {
        0
    } else if DESIGN_TOOLS.contains(&exe.as_str()) {
        1
    } else if BROWSERS.contains(&exe.as_str()) {
        2
    } else {
        3
    }
}

/// Label for images in «Todo»: «Captura 1440 × 960».
pub fn image_label(exe: Option<&str>) -> &'static str {
    lang::text().image_kinds[image_kind(exe)]
}

/// What finds an image in the search. In every language: it stays in the history even
/// if the language of Windows changes.
pub fn image_words(exe: Option<&str>) -> String {
    let words = lang::ALL.iter().flat_map(|t| [t.image_kinds[3], t.image_kinds[image_kind(exe)]]);
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_by_program() {
        assert_eq!(image_label(Some("SnippingTool.exe")), "Captura");
        assert_eq!(image_label(Some("Figma.exe")), "Diseño");
        assert_eq!(image_label(Some("Photoshop.exe")), "Diseño");
        assert_eq!(image_label(Some("chrome.exe")), "Foto");
        assert_eq!(image_label(Some("mspaint.exe")), "Imagen");
        assert_eq!(image_label(None), "Imagen");
        lang::with("en", || assert_eq!(image_label(Some("SnippingTool.exe")), "Screenshot"));
    }

    #[test]
    fn images_are_found_in_every_language() {
        assert_eq!(image_words(Some("SnippingTool.exe")), "Image Screenshot Imagen Captura");
        lang::with("en", || assert_eq!(image_words(Some("Figma.exe")), "Image Design Imagen Diseño"));
    }

    #[test]
    fn own_process_path_and_name() {
        let path = process_path(std::process::id()).expect("can read own path");
        assert!(exe_name(&path).to_lowercase().ends_with(".exe"));
        let notepad = PathBuf::from(r"C:\Windows\System32\notepad.exe");
        if notepad.exists() {
            let name = NameCache::default().get(&notepad);
            assert!(!name.is_empty() && !name.ends_with(".exe"), "got {name:?}");
        }
    }
}
