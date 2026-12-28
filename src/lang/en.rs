use super::Texts;

pub static TEXTS: Texts = Texts {
    windows_id: 0x09,
    code: "en",

    drawers: [
        ("All", ""),
        ("Favorites", "No favorites yet. To add one, right-click any item, or select it and press Ctrl+D."),
        ("Links", "You haven't copied any links yet."),
        ("Text", "You haven't copied any text yet."),
        ("Code", "You haven't copied any code yet."),
        ("Commands", "You haven't copied any commands yet."),
        ("Images", "You haven't copied any images yet."),
    ],
    search_in: |drawer| format!("Search {drawer}"),
    no_results: "Nothing matches in this drawer. Check the numbers on the left.",
    history_empty: "Nothing saved yet. Copy something and it will show up here.",
    history_unreadable: "The history couldn't be read.",
    range: |first, last| format!("{first} to {last}"),
    deleted: "Item deleted",
    favorite_added: "Added to Favorites",
    favorite_removed: "Removed from Favorites",
    undo: "Undo",
    copied_only: "Copied. Paste it with Ctrl+V",
    copy_failed: "Couldn't copy it. Try again.",
    image_kinds: ["Screenshot", "Design", "Photo", "Image"],
    search: "Search",
    close_search: "Close search",

    today: "Today",
    yesterday: "Yesterday",
    yesterday_short: "yesterday",
    recent: "Recent",
    months: [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
        "November", "December",
    ],
    months_short: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    month_of_year: |month, year| format!("{month} {year}"),

    menu_add_favorite: "Add to Favorites\tCtrl+D",
    menu_remove_favorite: "Remove from Favorites\tCtrl+D",
    menu_remove_favorite_here: "Remove from Favorites\tDel",
    menu_move_to: "Move to…",
    menu_delete: "Delete\tDel",
    menu_delete_here: "Delete from history",

    tray_paused: "Cliparium (paused)",
    tray_open: "Open",
    tray_pause: "Pause capture",
    tray_delete_last: "Delete last copied item",
    tray_settings: "Settings",
    tray_quit: "Quit",

    settings_title: "Cliparium settings",
    settings: "Settings",
    shortcut: "Shortcut to open",
    shortcut_waiting: "Press the keys…",
    shortcut_change: "Change",
    cancel: "Cancel",
    shortcut_needs_modifier: "Use at least Ctrl, Alt, Shift or Windows.",
    shortcut_bad_key: "That key can't be used.",
    shortcut_taken: "Another program uses that shortcut. Try another.",
    start: "Startup",
    autostart: "Start with Windows, hidden in the tray",
    limit: "Image limit",
    limit_help: "Deletes images copied longer ago than this. Text and favorites are never touched.",
    never: "Never",
    days: |days| format!("{days} days"),
    limit_confirm: |count, days| {
        format!(
            "Images copied more than {days} days ago, to be deleted now: {count}. This can't be undone.\n\nDelete them and set the limit?"
        )
    },
    history: "History",
    disk_used: |size| format!("Space used: {size}"),
    clear: "Delete all history",
    clear_confirm: "All saved text and images will be deleted, including favorites. This can't be undone.\n\nDelete all history?",
    excluded: "Excluded programs",
    excluded_help: "What you copy in these programs is not saved.",
    excluded_example: "MyVault.exe",
    remove: "Remove",
    add: "Add",
    theme: "Theme",
    theme_help: "Automatic uses Night when Windows is in dark mode.",
    theme_automatic: "Automatic",
    themes: ["Original", "Night", "Canvas", "Vivid", "Contrast", "Tints"],
    theme_chosen: |name| format!("{name}, selected"),

    keys: &[],

    start_shortcut_taken: |shortcut| {
        format!(
            "Another program already uses the shortcut {shortcut}, so Cliparium can't use it.\n\nChoose a different one in Settings."
        )
    },
    start_failed: |error, folder| format!("{error}\n\nData folder: {folder}."),
    no_data_folder: "The LOCALAPPDATA variable is missing.",
    welcome: |shortcut| {
        format!(
            "Cliparium is running and keeps what you copy.\n\nPress {shortcut} wherever you want to paste.\n\nIts icon is next to the clock. If you don't see it, click the ^ arrow on the taskbar. You can drag the icon out of there to keep it in sight."
        )
    },
    other_stuck: "Cliparium is already open, but it isn't responding.\n\nEnd it in the Task Manager (Ctrl + Shift + Esc), or restart the computer, and open it again.",
    crashed: |place| {
        format!(
            "Cliparium has stopped because of an error. Your history is still saved.\n\nIf it happens again, please report this at github.com/Cris9870/cliparium/issues:\n\n{place}"
        )
    },
    window_failed: |error| format!("The window couldn't be created: {error}"),
    autostart_failed: "Windows didn't allow changing the automatic start.",
    limit_invalid: "That limit isn't valid.",
    listen_failed: |error| format!("Couldn't listen to the clipboard: {error}"),
    listen_window_failed: |error| format!("Couldn't create the clipboard window: {error}"),
    image_damaged: "The saved image is damaged.",
    clipboard_busy: "Another program is using the clipboard.",
    clipboard_memory: "There isn't enough memory for the clipboard.",
    key_unreadable: "The key of the history couldn't be opened. Only the Windows user who created it can open it, on this same computer.",
    key_missing: "The key file is missing, but the history exists. No new key will be created, so the history isn't lost.",
    key_corrupt: "The key file is damaged.",
    key_io: |error| format!("The key couldn't be read or saved: {error}"),
    key_random: "Windows couldn't generate random numbers.",
    key_protect: "Windows couldn't protect the key.",
    file_damaged: "The encrypted file is damaged or belongs to another history.",
    store_wrong_key: "The key doesn't open the history. No file has been changed.",
    store_database: |error| format!("Database error: {error}"),
    store_io: |error| format!("A file couldn't be read or saved: {error}"),
    store_crypto: "A file couldn't be encrypted or decrypted.",
};
