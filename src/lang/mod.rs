//! Every text people read, in each language: English, and Spanish when Windows is in
//! Spanish. To add a language, copy `en.rs`, translate it and add it to [`ALL`]; the
//! compiler tells if a text is missing.

mod en;
mod es;

use std::sync::OnceLock;

/// The first one is used when Windows is in a language that is not here.
pub static ALL: [&Texts; 2] = [&en::TEXTS, &es::TEXTS];

pub struct Texts {
    /// Primary language of Windows (the low 10 bits of a LANGID): 0x09 English, 0x0a Spanish…
    pub windows_id: u16,
    /// Short name, also for DirectWrite.
    pub code: &'static str,

    // Main window
    /// Name and text when empty, in the order of `drawers::DRAWERS`.
    pub drawers: [(&'static str, &'static str); 7],
    /// Gets the name of the drawer in lowercase.
    pub search_in: fn(&str) -> String,
    pub no_results: &'static str,
    pub history_empty: &'static str,
    pub history_unreadable: &'static str,
    /// «1 to 9»: the items on screen.
    pub range: fn(&str, &str) -> String,
    pub deleted: &'static str,
    pub favorite_added: &'static str,
    pub favorite_removed: &'static str,
    pub undo: &'static str,
    pub copied_only: &'static str,
    pub copy_failed: &'static str,
    /// Screenshot, design, photo and any other image (see `source::image_kind`).
    pub image_kinds: [&'static str; 4],
    pub search: &'static str,
    pub close_search: &'static str,

    // Dates
    pub today: &'static str,
    pub yesterday: &'static str,
    /// Next to an item, in lowercase if the language does so.
    pub yesterday_short: &'static str,
    pub recent: &'static str,
    pub months: [&'static str; 12],
    pub months_short: [&'static str; 12],
    pub month_of_year: fn(&str, i32) -> String,

    // Menu of an item. After the tab comes the key that does the same.
    pub menu_add_favorite: &'static str,
    pub menu_remove_favorite: &'static str,
    /// Inside the favourites, where Delete does it.
    pub menu_remove_favorite_here: &'static str,
    pub menu_move_to: &'static str,
    pub menu_delete: &'static str,
    /// Inside the favourites, where Delete does something else.
    pub menu_delete_here: &'static str,

    // Tray
    pub tray_paused: &'static str,
    pub tray_open: &'static str,
    pub tray_pause: &'static str,
    pub tray_delete_last: &'static str,
    pub tray_settings: &'static str,
    pub tray_quit: &'static str,

    // Settings
    pub settings_title: &'static str,
    pub settings: &'static str,
    pub shortcut: &'static str,
    pub shortcut_waiting: &'static str,
    pub shortcut_change: &'static str,
    pub cancel: &'static str,
    pub shortcut_needs_modifier: &'static str,
    pub shortcut_bad_key: &'static str,
    pub shortcut_taken: &'static str,
    pub start: &'static str,
    pub autostart: &'static str,
    pub limit: &'static str,
    pub limit_help: &'static str,
    pub never: &'static str,
    pub days: fn(u32) -> String,
    /// Gets how many images and the days.
    pub limit_confirm: fn(&str, u32) -> String,
    pub history: &'static str,
    pub disk_used: fn(&str) -> String,
    pub clear: &'static str,
    pub clear_confirm: &'static str,
    pub excluded: &'static str,
    pub excluded_help: &'static str,
    pub excluded_example: &'static str,
    pub remove: &'static str,
    pub add: &'static str,
    pub theme: &'static str,
    pub theme_help: &'static str,
    pub theme_automatic: &'static str,
    /// In the order of `theme::THEMES`.
    pub themes: [&'static str; 6],
    /// Only for screen readers.
    pub theme_chosen: fn(&str) -> String,

    // Keys whose name is not the English one in `hotkey`, by their saved name.
    pub keys: &'static [(&'static str, &'static str)],

    // Messages and errors
    /// Gets the shortcut that another program has.
    pub start_shortcut_taken: fn(&str) -> String,
    /// Gets what failed and the data folder.
    pub start_failed: fn(&str, &str) -> String,
    pub no_data_folder: &'static str,
    /// After installing, and the first time it runs. Gets the shortcut.
    pub welcome: fn(&str) -> String,
    /// Another copy is running, but it has no window.
    pub other_stuck: &'static str,
    /// Gets the version and the place in the code.
    pub crashed: fn(&str) -> String,
    pub window_failed: fn(&str) -> String,
    pub autostart_failed: &'static str,
    pub limit_invalid: &'static str,
    pub listen_failed: fn(&str) -> String,
    pub listen_window_failed: fn(&str) -> String,
    pub image_damaged: &'static str,
    pub clipboard_busy: &'static str,
    pub clipboard_memory: &'static str,
    pub key_unreadable: &'static str,
    pub key_missing: &'static str,
    pub key_corrupt: &'static str,
    pub key_io: fn(&str) -> String,
    pub key_random: &'static str,
    pub key_protect: &'static str,
    pub file_damaged: &'static str,
    pub store_wrong_key: &'static str,
    pub store_database: fn(&str) -> String,
    pub store_io: fn(&str) -> String,
    pub store_crypto: &'static str,
}

static CHOSEN: OnceLock<&'static Texts> = OnceLock::new();

/// The texts in the language of Windows, chosen once.
#[cfg(not(test))]
pub fn text() -> &'static Texts {
    CHOSEN.get_or_init(|| {
        // For development: the other language, without changing Windows.
        let asked = if cfg!(debug_assertions) { std::env::var("CLIPARIUM_LANG").ok() } else { None };
        asked.and_then(|code| by_code(&code)).unwrap_or_else(|| for_windows(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() }))
    })
}

/// Chooses the language instead of Windows, before any text is used. For the examples.
pub fn choose(code: &str) -> bool {
    by_code(code).is_some_and(|texts| CHOSEN.set(texts).is_ok())
}

fn by_code(code: &str) -> Option<&'static Texts> {
    ALL.iter().find(|t| t.code == code).copied()
}

fn for_windows(langid: u16) -> &'static Texts {
    ALL.iter().find(|t| t.windows_id == langid & 0x3ff).unwrap_or(&ALL[0])
}

#[cfg(test)]
pub use testing::{text, with};

/// Tests give the same result on every computer: Spanish, unless they ask for another.
#[cfg(test)]
mod testing {
    use super::*;
    use std::cell::Cell;

    thread_local!(static CURRENT: Cell<&'static Texts> = const { Cell::new(&es::TEXTS) });

    pub fn text() -> &'static Texts {
        CURRENT.get()
    }

    pub fn with(code: &str, test: impl FnOnce()) {
        let before = CURRENT.replace(by_code(code).expect("language"));
        test();
        CURRENT.set(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_windows() {
        for spanish in [0x0c0a, 0x080a, 0x280a] {
            assert_eq!(for_windows(spanish).code, "es", "{spanish:x}: Spain, Mexico, Peru");
        }
        for other in [0x0409, 0x0809, 0x0407, 0x0411, 0] {
            assert_eq!(for_windows(other).code, "en", "{other:x}");
        }
        assert!(by_code("xx").is_none());
    }
}
