//! Clipboard capture. A listener thread with its own message loop receives
//! `WM_CLIPBOARDUPDATE`, copies the data out and closes the clipboard right away;
//! a worker thread does the slow part (decoding, PNG, database).

pub mod image;

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
    RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WNDCLASSW,
};
use windows::core::w;

use crate::classify::{self, Content, Drawer};
use crate::settings::Settings;
use crate::source::{self, NameCache};
use crate::store::{self, ContentKind, NewItem, Store};

/// `OpenClipboard` fails while another program holds the clipboard.
/// Waits grow 5, 10, … 50 ms: at most 275 ms in total.
const OPEN_ATTEMPTS: u64 = 10;

/// Called after each copy that changed the history.
pub type OnSaved = Box<dyn Fn() + Send>;

/// Starts capturing. Returns once the listener is registered with Windows.
/// While `paused` is set, copies are not even read.
pub fn start(
    store: Arc<Mutex<Store>>,
    settings: Arc<RwLock<Settings>>,
    paused: Arc<AtomicBool>,
    on_saved: OnSaved,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<Snapshot>();
    thread::Builder::new()
        .name("clipboard-worker".into())
        .spawn(move || worker(rx, store, settings, on_saved))
        .map_err(|e| e.to_string())?;

    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
    thread::Builder::new()
        .name("clipboard-listener".into())
        .spawn(move || listener(tx, paused, ready_tx))
        .map_err(|e| e.to_string())?;
    ready_rx.recv().map_err(|e| e.to_string())?
}

/// What the listener copies out of the clipboard. Lives only in memory.
struct Snapshot {
    copied_at: i64,
    source_path: Option<PathBuf>,
    data: Data,
}

enum Data {
    Text(String),
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

// ---------------------------------------------------------------- listener thread

struct ListenerState {
    tx: Sender<Snapshot>,
    paused: Arc<AtomicBool>,
    formats: Formats,
    last_sequence: u32,
    own_pid: u32,
}

thread_local! {
    static STATE: RefCell<Option<ListenerState>> = const { RefCell::new(None) };
}

/// Registered clipboard formats.
struct Formats {
    png: u32,
    exclude_from_monitoring: u32,
    can_include_in_history: u32,
    viewer_ignore: u32,
}

impl Formats {
    fn register() -> Formats {
        unsafe {
            Formats {
                png: RegisterClipboardFormatW(w!("PNG")),
                exclude_from_monitoring: RegisterClipboardFormatW(w!(
                    "ExcludeClipboardContentFromMonitorProcessing"
                )),
                can_include_in_history: RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
                viewer_ignore: RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")),
            }
        }
    }
}

fn listener(tx: Sender<Snapshot>, paused: Arc<AtomicBool>, ready: mpsc::SyncSender<Result<(), String>>) {
    let hwnd = match create_listener_window() {
        Ok(hwnd) => hwnd,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    STATE.with_borrow_mut(|s| {
        *s = Some(ListenerState {
            tx,
            paused,
            formats: Formats::register(),
            last_sequence: 0,
            own_pid: std::process::id(),
        })
    });
    if let Err(e) = unsafe { AddClipboardFormatListener(hwnd) } {
        let _ = ready.send(Err(format!("No se pudo escuchar el portapapeles: {e}")));
        return;
    }
    let _ = ready.send(Ok(()));

    let mut msg = MSG::default();
    // GetMessageW returns -1 on error and 0 on WM_QUIT.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        unsafe { DispatchMessageW(&msg) };
    }
}

fn create_listener_window() -> Result<HWND, String> {
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = w!("ClipariumClipboardListener");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly if the class already exists (e.g. in tests).
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| format!("No se pudo crear la ventana del portapapeles: {e}"))
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        STATE.with_borrow_mut(|s| {
            if let Some(state) = s {
                on_clipboard_update(hwnd, state);
            }
        });
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn on_clipboard_update(hwnd: HWND, state: &mut ListenerState) {
    // Several notifications can arrive for one change; read each change once.
    let sequence = unsafe { GetClipboardSequenceNumber() };
    if sequence == state.last_sequence {
        return;
    }
    state.last_sequence = sequence;
    if state.paused.load(Ordering::Relaxed) {
        return;
    }
    let copied_at = now_ms();

    let pid = source::clipboard_source_pid();
    if pid == Some(state.own_pid) {
        return; // Our own paste.
    }
    if !open_clipboard(hwnd) {
        return;
    }
    let data = read_clipboard(&state.formats);
    let _ = unsafe { CloseClipboard() };

    if let Some(data) = data {
        let source_path = pid.and_then(source::process_path);
        let _ = state.tx.send(Snapshot { copied_at, source_path, data });
    }
}

fn open_clipboard(hwnd: HWND) -> bool {
    for attempt in 1..=OPEN_ATTEMPTS {
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(5 * attempt));
    }
    false
}

/// Which formats are on the clipboard, as far as the capture rules care.
#[derive(Default, Clone, Copy)]
struct Available {
    sensitive: bool,
    files: bool,
    text: bool,
    png: bool,
    dibv5: bool,
    dib: bool,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Choice {
    Text,
    Png,
    DibV5,
    Dib,
}

/// Formats to try, best first. Text wins over an image (Excel copies both).
fn candidates(a: Available) -> Vec<Choice> {
    if a.sensitive || a.files {
        return Vec::new();
    }
    [(a.text, Choice::Text), (a.png, Choice::Png), (a.dibv5, Choice::DibV5), (a.dib, Choice::Dib)]
        .into_iter()
        .filter_map(|(present, choice)| present.then_some(choice))
        .collect()
}

fn read_clipboard(formats: &Formats) -> Option<Data> {
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f) }.is_ok();
    let excluded_from_history = has(formats.can_include_in_history)
        && global_bytes(formats.can_include_in_history)
            .and_then(|b| b.get(..4).map(|v| u32::from_le_bytes(v.try_into().unwrap())))
            == Some(0);
    let available = Available {
        sensitive: has(formats.exclude_from_monitoring)
            || has(formats.viewer_ignore)
            || excluded_from_history,
        files: has(CF_HDROP.0 as u32),
        text: has(CF_UNICODETEXT.0 as u32),
        png: has(formats.png),
        dibv5: has(CF_DIBV5.0 as u32),
        dib: has(CF_DIB.0 as u32),
    };
    candidates(available).into_iter().find_map(|choice| match choice {
        Choice::Text => read_text().filter(|t| !t.trim().is_empty()).map(Data::Text),
        Choice::Png => global_bytes(formats.png).map(Data::Png),
        Choice::DibV5 => global_bytes(CF_DIBV5.0 as u32).map(Data::Dib),
        Choice::Dib => global_bytes(CF_DIB.0 as u32).map(Data::Dib),
    })
}

fn read_text() -> Option<String> {
    let bytes = global_bytes(CF_UNICODETEXT.0 as u32)?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// Copies one format's memory block. The clipboard must be open.
fn global_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format).ok().filter(|h| !h.is_invalid())?;
        let global = HGLOBAL(handle.0);
        let size = GlobalSize(global);
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), size).to_vec();
        // Returns an "error" when the lock count reaches zero, which is the normal case.
        let _ = GlobalUnlock(global);
        Some(bytes)
    }
}

// ---------------------------------------------------------------- writing (paste)

pub enum PasteData {
    Text(String),
    /// PNG bytes; written as `CF_DIBV5` and as PNG.
    Image(Vec<u8>),
}

/// Puts `data` on the clipboard. `owner` must be a window of this app, so the
/// listener recognises the change as ours and does not save it again.
pub fn write(owner: HWND, data: &PasteData) -> Result<(), String> {
    let mut blocks: Vec<(u32, Vec<u8>)> = match data {
        PasteData::Text(text) => {
            let utf16: Vec<u8> =
                text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            vec![(CF_UNICODETEXT.0 as u32, utf16)]
        }
        PasteData::Image(png) => {
            let img = image::decode_png(png).ok_or("La imagen guardada está dañada.")?;
            let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
            vec![(CF_DIBV5.0 as u32, image::encode_dibv5(&img)), (png_format, png.clone())]
        }
    };
    // Made-up items pasted while developing must not enter the history of the installed app.
    if cfg!(debug_assertions) {
        blocks.push((unsafe { RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")) }, vec![0]));
    }
    if !open_clipboard(owner) {
        return Err("Otro programa está usando el portapapeles.".into());
    }
    let result = unsafe { EmptyClipboard() }
        .map_err(|e| e.to_string())
        .and_then(|_| blocks.iter().try_for_each(|(format, bytes)| set_global(*format, bytes)));
    let _ = unsafe { CloseClipboard() };
    result
}

/// Whether some program has the clipboard open right now.
pub fn is_busy() -> bool {
    // The owner of the open clipboard may be unknown, so try to open it.
    let opened = unsafe { OpenClipboard(None) }.is_ok();
    if opened {
        let _ = unsafe { CloseClipboard() };
    }
    !opened
}

fn set_global(format: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.to_string())?;
        let ptr = GlobalLock(global);
        if ptr.is_null() {
            let _ = GlobalFree(Some(global));
            return Err("No hay memoria para el portapapeles.".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(global);
        // On success the clipboard owns the memory; on failure it is still ours.
        if let Err(e) = SetClipboardData(format, Some(HANDLE(global.0))) {
            let _ = GlobalFree(Some(global));
            return Err(e.to_string());
        }
        Ok(())
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// ---------------------------------------------------------------- worker thread

fn worker(
    rx: Receiver<Snapshot>,
    store: Arc<Mutex<Store>>,
    settings: Arc<RwLock<Settings>>,
    on_saved: OnSaved,
) {
    let mut names = NameCache::default();
    for snapshot in rx {
        // Errors are dropped on purpose: reporting them could leak copied content.
        if let Ok(true) = process(snapshot, &store, &settings, &mut names) {
            on_saved();
        }
    }
}

fn process(
    snapshot: Snapshot,
    store: &Mutex<Store>,
    settings: &RwLock<Settings>,
    names: &mut NameCache,
) -> store::Result<bool> {
    let exe = snapshot.source_path.as_deref().map(source::exe_name);
    let excluded = exe
        .as_deref()
        .is_some_and(|exe| settings.read().unwrap_or_else(|e| e.into_inner()).is_excluded(exe));
    if excluded {
        return Ok(false);
    }
    let source_name = snapshot.source_path.as_deref().map(|p| names.get(p));
    let lock = || store.lock().unwrap_or_else(|e| e.into_inner());

    match snapshot.data {
        Data::Text(text) => {
            let normalized = store::normalize(&text);
            lock().save(&NewItem {
                drawer: classify::classify(Content::Text(&text), exe.as_deref()),
                content: &text,
                normalized: &normalized,
                source_exe: exe.as_deref(),
                source_name: source_name.as_deref(),
                size: None,
                hash: store::content_hash(ContentKind::Text, text.as_bytes()),
                copied_at: snapshot.copied_at,
            })?;
        }
        Data::Png(_) | Data::Dib(_) => {
            let (img, original_png) = match snapshot.data {
                Data::Png(bytes) => (image::decode_png(&bytes), Some(bytes)),
                Data::Dib(bytes) => (image::decode_dib(&bytes), None),
                Data::Text(_) => unreachable!(),
            };
            let Some(img) = img else { return Ok(false) };
            let hash = image::pixel_hash(&img);
            if lock().repeat_if_exists(&hash, snapshot.copied_at)?.is_some() {
                return Ok(true);
            }
            let Some(png) = original_png.or_else(|| image::encode_png(&img)) else {
                return Ok(false);
            };
            let Some(thumb) = image::encode_png(&image::thumbnail(&img)) else {
                return Ok(false);
            };
            let label = source::image_label(exe.as_deref());
            let normalized = store::normalize(&format!(
                "imagen {label} {} {}",
                source_name.as_deref().unwrap_or_default(),
                exe.as_deref().unwrap_or_default()
            ));
            let store = lock();
            let file_id = store.write_image_files(&png, &thumb)?;
            let saved = store.save(&NewItem {
                drawer: Drawer::Images,
                content: &file_id,
                normalized: &normalized,
                source_exe: exe.as_deref(),
                source_name: source_name.as_deref(),
                size: Some(img.dimensions()),
                hash,
                copied_at: snapshot.copied_at,
            });
            if saved.is_err() {
                store.remove_image_files(&file_id);
            }
            saved?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_or_files_are_never_read() {
        let all = Available { text: true, png: true, dibv5: true, dib: true, ..Default::default() };
        assert!(candidates(Available { sensitive: true, ..all }).is_empty());
        assert!(candidates(Available { files: true, ..all }).is_empty());
    }

    #[test]
    fn text_wins_over_image() {
        let excel = Available { text: true, png: true, dib: true, ..Default::default() };
        assert_eq!(candidates(excel), vec![Choice::Text, Choice::Png, Choice::Dib]);
    }

    #[test]
    fn png_preferred_over_dib() {
        let image = Available { png: true, dibv5: true, dib: true, ..Default::default() };
        assert_eq!(candidates(image)[0], Choice::Png);
        let only_dib = Available { dib: true, ..Default::default() };
        assert_eq!(candidates(only_dib), vec![Choice::Dib]);
        assert!(candidates(Available::default()).is_empty());
    }

    /// Uses the real clipboard, so it is not run by default:
    /// `cargo test -- --ignored --test-threads=1`
    #[test]
    #[ignore]
    fn fifty_quick_copies_from_another_program_are_all_saved() {
        let dir = tempfile::tempdir().unwrap();
        let key = crate::crypto::load_or_create(dir.path(), false).unwrap();
        let store = Arc::new(Mutex::new(Store::open(dir.path(), &key).unwrap()));
        start(store.clone(), Arc::new(RwLock::new(Settings::default())), Arc::default(), Box::new(|| {})).unwrap();

        // 50 copies, 50 ms apart: faster than anyone can press Ctrl+C.
        let status = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "1..50 | % { Set-Clipboard -Value \"cliparium prueba $_\"; Start-Sleep -Milliseconds 50 }",
            ])
            .status()
            .unwrap();
        assert!(status.success());

        let mut total = 0;
        for _ in 0..100 {
            total = store.lock().unwrap().counts().unwrap().total;
            if total >= 50 {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(total, 50);
        let counts = store.lock().unwrap().counts().unwrap();
        assert_eq!(counts.by_drawer[1], 50, "all go to Textos");
    }

    /// Real clipboard too: `cargo test -- --ignored --test-threads=1`
    #[test]
    #[ignore]
    fn sensitive_text_and_files_are_skipped_images_are_saved() {
        let dir = tempfile::tempdir().unwrap();
        let key = crate::crypto::load_or_create(dir.path(), false).unwrap();
        let store = Arc::new(Mutex::new(Store::open(dir.path(), &key).unwrap()));
        start(store.clone(), Arc::new(RwLock::new(Settings::default())), Arc::default(), Box::new(|| {})).unwrap();

        let script = r#"
            Add-Type -AssemblyName System.Windows.Forms, System.Drawing
            $C = [System.Windows.Forms.Clipboard]
            function Mark($text, $format, [byte[]]$value) {
                $d = New-Object System.Windows.Forms.DataObject
                $d.SetData([System.Windows.Forms.DataFormats]::UnicodeText, $text)
                $d.SetData($format, (New-Object IO.MemoryStream(,$value)))
                $C::SetDataObject($d, $true); Start-Sleep -Milliseconds 300
            }
            Mark 'secreto-uno' 'ExcludeClipboardContentFromMonitorProcessing' @(0)
            Mark 'secreto-dos' 'CanIncludeInClipboardHistory' @(0,0,0,0)
            Mark 'secreto-tres' 'Clipboard Viewer Ignore' @(0)
            $files = New-Object System.Collections.Specialized.StringCollection
            [void]$files.Add('C:\Windows\win.ini')
            $C::SetFileDropList($files); Start-Sleep -Milliseconds 300
            $bmp = New-Object System.Drawing.Bitmap 300, 200
            $g = [System.Drawing.Graphics]::FromImage($bmp); $g.Clear([System.Drawing.Color]::Coral); $g.Dispose()
            $C::SetImage($bmp); Start-Sleep -Milliseconds 300
            $C::SetImage($bmp); Start-Sleep -Milliseconds 300
        "#;
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .status()
            .unwrap();
        assert!(status.success());
        thread::sleep(Duration::from_millis(1500));

        let counts = store.lock().unwrap().counts().unwrap();
        assert_eq!(counts.by_drawer[4], 1, "one image, the repeat is not duplicated");
        assert_eq!(counts.total, 1, "sensitive texts and files are not saved");
    }

    /// Real clipboard: what Cliparium writes must be readable by other programs.
    #[test]
    #[ignore]
    fn written_text_and_image_are_readable_by_other_programs() {
        let owner = create_listener_window().unwrap();
        let read_by_powershell = |command: &str| {
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", command])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };

        let text = "Línea uno — ñ 😀\r\nlínea dos";
        write(owner, &PasteData::Text(text.into())).unwrap();
        let back = read_by_powershell(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; \
             [System.Windows.Forms.Clipboard]::GetText()",
        );
        assert_eq!(back, text);

        let img = ::image::RgbaImage::from_fn(40, 30, |x, _| ::image::Rgba([200, x as u8 * 6, 50, 255]));
        write(owner, &PasteData::Image(image::encode_png(&img).unwrap())).unwrap();
        let size = read_by_powershell(
            "Add-Type -AssemblyName System.Windows.Forms; $i = [System.Windows.Forms.Clipboard]::GetImage(); \
             \"$($i.Width)x$($i.Height)\"",
        );
        assert_eq!(size, "40x30");
        assert!(open_clipboard(owner));
        let dib = global_bytes(CF_DIBV5.0 as u32);
        let png = global_bytes(unsafe { RegisterClipboardFormatW(w!("PNG")) });
        let _ = unsafe { CloseClipboard() };
        assert_eq!(image::decode_dib(&dib.unwrap()).unwrap(), img);
        assert_eq!(image::decode_png(&png.unwrap()).unwrap(), img);
    }
}
