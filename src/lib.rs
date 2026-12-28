mod autostart;
pub mod classify;
pub mod clipboard;
pub mod crypto;
mod failure;
mod hotkey;
mod instance;
pub mod lang;
mod maintenance;
mod paste;
pub mod settings;
pub mod source;
pub mod store;
pub mod ui;
mod window;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MSG,
    MessageBoxW, PostMessageW, TranslateMessage,
};
use windows::core::{HSTRING, w};

use hotkey::Shortcut;
use lang::text;
use settings::{IMAGE_LIMITS, Settings};
use store::Store;
use ui::{main_window, settings_window, tray};

/// The app was called Cajones before 0.5.0.
/// Folder of the history inside `%LOCALAPPDATA%`. Never change it: the key and the
/// history of every earlier version are there.
const DATA_FOLDER: &str = "com.cajones.app";

/// Everything shared between the interface and the background threads.
pub(crate) struct App {
    pub store: Arc<Mutex<Store>>,
    pub settings: Arc<RwLock<Settings>>,
    /// «Pausar captura» in the tray.
    pub paused: Arc<AtomicBool>,
    /// Main window, for messages from other threads. 0 until it exists.
    window: AtomicIsize,
}

impl App {
    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn window(&self) -> HWND {
        HWND(self.window.load(Ordering::Relaxed) as *mut _)
    }

    /// Posts a message to the main window from any thread.
    pub fn post(&self, message: u32) {
        let window = self.window();
        if !window.is_invalid() {
            let _ = unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn history_changed(&self) {
        self.post(main_window::MSG_HISTORY_CHANGED);
    }

    /// Saves to the database first, then makes the change live.
    fn save_settings(&self, settings: Settings) -> Result<(), String> {
        settings::save(&self.store(), &settings).map_err(|e| e.to_string())?;
        *self.settings.write().unwrap_or_else(|e| e.into_inner()) = settings;
        Ok(())
    }

    // ------------------------------------------------------------ what «Ajustes» changes

    pub fn set_shortcut(&self, shortcut: Shortcut) -> Result<(), String> {
        let mut settings = self.settings();
        if Shortcut::parse(&settings.shortcut) == Some(shortcut) && main_window::has_shortcut() {
            return Ok(());
        }
        if !main_window::change_shortcut(shortcut) {
            return Err(text().shortcut_taken.into());
        }
        settings.shortcut = shortcut.save();
        self.save_settings(settings)
    }

    pub fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        autostart::set(enabled)?;
        let mut settings = self.settings();
        settings.autostart_configured = true;
        self.save_settings(settings)
    }

    pub fn set_excluded_programs(&self, programs: &[String]) -> Result<(), String> {
        let mut settings = self.settings();
        settings.excluded_programs = settings::clean_programs(programs);
        self.save_settings(settings)
    }

    /// Saves the limit and applies it at once. Returns how many images were removed.
    pub fn set_image_limit(&self, days: Option<u32>) -> Result<usize, String> {
        if days.is_some_and(|d| !IMAGE_LIMITS.contains(&d)) {
            return Err(text().limit_invalid.into());
        }
        let mut settings = self.settings();
        settings.image_limit_days = days;
        self.save_settings(settings)?;
        let removed = maintenance::apply_image_limit(&self.store, days).map_err(|e| e.to_string())?;
        if removed > 0 {
            self.history_changed();
        }
        Ok(removed)
    }

    pub fn set_theme(&self, id: &str) -> Result<(), String> {
        let mut settings = self.settings();
        settings.theme = id.to_string();
        self.save_settings(settings)?;
        main_window::apply_theme();
        Ok(())
    }

    /// «Borrar todo el historial», after the confirmation.
    pub fn clear_history(&self) -> Result<(), String> {
        self.store().clear_all().map_err(|e| e.to_string())?;
        self.history_changed();
        Ok(())
    }

    /// An empty history, without the threads that listen to the clipboard.
    #[cfg(test)]
    pub fn for_tests(dir: &Path) -> Arc<App> {
        let key = crypto::load_or_create(dir, false).unwrap();
        Arc::new(App {
            store: Arc::new(Mutex::new(Store::open(dir, &key).unwrap())),
            settings: Arc::default(),
            paused: Arc::default(),
            window: AtomicIsize::new(0),
        })
    }

    // ------------------------------------------------------------ what the tray does

    pub fn delete_latest(&self) {
        let deleted = {
            let store = self.store();
            matches!(store.latest(), Ok(Some(id)) if store.delete(id, clipboard::now_ms()).unwrap_or(false))
        };
        if deleted {
            maintenance::purge_later(self.store.clone());
            self.history_changed();
        }
    }
}

pub fn run() {
    no_crash_reports();
    failure::report_all();
    let asked = |option: &str| std::env::args().any(|a| a == option);
    // `--ajustes` opens the settings; starting it again shows the window.
    let open_settings = asked("--ajustes");
    let Some(_instance) = instance::acquire() else {
        let message = if open_settings { main_window::MSG_OPEN_SETTINGS } else { main_window::MSG_SHOW };
        if !instance::wake(main_window::CLASS, message) {
            message_box(text().other_stuck, MB_OK | MB_ICONWARNING);
        }
        return;
    };

    let app = match data_dir().ok_or_else(|| text().no_data_folder.to_string()).and_then(|d| start(&d)) {
        Ok(app) => app,
        Err(message) => {
            message_box(
                &(text().start_failed)(&message, &format!("%LOCALAPPDATA%\\{DATA_FOLDER}")),
                MB_OK | MB_ICONERROR,
            );
            std::process::exit(1);
        }
    };
    if let Err(e) = main_window::create(app.clone()) {
        message_box(&(text().window_failed)(&e.to_string()), MB_OK | MB_ICONERROR);
        std::process::exit(1);
    }
    tray::add(app.window());
    autostart::keep_from_old_name();
    // The installer asks for the welcome. Development builds never save that they ran.
    let welcome = asked("--welcome") || !cfg!(debug_assertions) && !app.settings().autostart_configured;
    configure_autostart_once(&app);

    let saved = app.settings().shortcut;
    let shortcut = Shortcut::parse(&saved);
    if !shortcut.is_some_and(main_window::change_shortcut) {
        let name = shortcut.map_or(saved, |s| s.label());
        message_box(&(text().start_shortcut_taken)(&name), MB_OK | MB_ICONWARNING);
        settings_window::open(&app);
    } else if open_settings {
        settings_window::open(&app);
    } else if let Some(shortcut) = shortcut.filter(|_| welcome) {
        // Windows hides the icons of new programs, so without this nothing would be seen.
        message_box(&(text().welcome)(&shortcut.label()), MB_OK | MB_ICONINFORMATION);
    } else if !asked(autostart::HIDDEN) {
        main_window::show();
    }

    let mut message = MSG::default();
    // GetMessageW returns -1 on error and 0 on WM_QUIT.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        if settings_window::handles(&message) {
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    maintenance::purge_now(&app.store);
    settings_window::destroy();
    main_window::destroy();
}

/// If the program ever fails, Windows would save a copy of its memory, with copied
/// texts in it, in `%LOCALAPPDATA%\CrashDumps`, and could send a report.
fn no_crash_reports() {
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
}

/// Development builds can point at a separate history (e.g. the generated one);
/// release builds always use the real data folder.
fn data_dir() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("CLIPARIUM_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(DATA_FOLDER))
}

fn start(dir: &Path) -> Result<Arc<App>, String> {
    let existing = dir.join(store::DB_FILE).exists();
    let key = crypto::load_or_create(dir, existing).map_err(|e| e.to_string())?;
    let store = Store::open(dir, &key).map_err(|e| e.to_string())?;
    let settings = settings::load(&store).map_err(|e| e.to_string())?;

    let app = Arc::new(App {
        store: Arc::new(Mutex::new(store)),
        settings: Arc::new(RwLock::new(settings)),
        paused: Arc::default(),
        window: AtomicIsize::new(0),
    });
    let notify = |app: &Arc<App>| {
        let app = app.clone();
        move || app.history_changed()
    };
    clipboard::start(app.store.clone(), app.settings.clone(), app.paused.clone(), Box::new(notify(&app)))?;
    maintenance::start(app.store.clone(), app.settings.clone(), notify(&app));
    Ok(app)
}

/// The app starts with Windows by default. That is set once, at the first start of
/// an installed build; afterwards only the switch in Ajustes changes it.
/// Development builds never register themselves.
fn configure_autostart_once(app: &App) {
    if !cfg!(debug_assertions) && !app.settings().autostart_configured {
        let _ = app.set_autostart(true);
    }
}

fn message_box(text: &str, style: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Cliparium"), style | MB_SETFOREGROUND) };
}
