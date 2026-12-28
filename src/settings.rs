//! User preferences, stored as one JSON value inside the encrypted database.

use serde::{Deserialize, Serialize};

use crate::store::{self, Store};
use crate::ui::theme;

const SETTINGS_KEY: &str = "settings";

/// Well-known password managers. Most also mark their copies as sensitive,
/// but this list catches the ones that don't.
const DEFAULT_EXCLUDED: &[&str] = &[
    "1Password.exe",
    "KeePass.exe",
    "KeePassXC.exe",
    "Bitwarden.exe",
    "Dashlane.exe",
    "Enpass.exe",
    "NordPass.exe",
    "Keeper Password Manager.exe",
    "Proton Pass.exe",
    "RoboForm.exe",
    "LastPass.exe",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Executable file names whose copies are never saved.
    pub excluded_programs: Vec<String>,
    /// Global shortcut that opens and closes the window.
    pub shortcut: String,
    /// Images last copied longer ago are removed. `None` (the default): never.
    pub image_limit_days: Option<u32>,
    /// Id of the look of the main window (`ui::theme`). A text, so that a theme of a
    /// later version does not make all the settings unreadable.
    pub theme: String,
    /// Starting with Windows was turned on once at the first start; after that
    /// only the user changes it.
    pub autostart_configured: bool,
}

/// The choices offered for the image limit, besides «nunca».
pub const IMAGE_LIMITS: [u32; 3] = [30, 90, 365];

pub const DEFAULT_SHORTCUT: &str = "Ctrl+Shift+V";

impl Default for Settings {
    fn default() -> Self {
        Settings {
            excluded_programs: DEFAULT_EXCLUDED.iter().map(|s| s.to_string()).collect(),
            shortcut: DEFAULT_SHORTCUT.to_string(),
            image_limit_days: None,
            theme: theme::DEFAULT.to_string(),
            autostart_configured: false,
        }
    }
}

impl Settings {
    pub fn is_excluded(&self, exe: &str) -> bool {
        self.excluded_programs.iter().any(|p| p.eq_ignore_ascii_case(exe))
    }
}

/// File names as typed in Ajustes: `.exe` added where missing; paths and repeats left out.
pub fn clean_programs(programs: &[String]) -> Vec<String> {
    let mut clean: Vec<String> = Vec::new();
    for program in programs {
        let name = program.trim().trim_matches('"');
        if name.is_empty() || name.contains(['\\', '/']) {
            continue;
        }
        let has_extension = name.to_ascii_lowercase().ends_with(".exe");
        let name = if has_extension { name.to_string() } else { format!("{name}.exe") };
        if !clean.iter().any(|p| p.eq_ignore_ascii_case(&name)) {
            clean.push(name);
        }
    }
    clean
}

/// Missing or unreadable settings fall back to the defaults.
pub fn load(store: &Store) -> store::Result<Settings> {
    Ok(store
        .setting(SETTINGS_KEY)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

pub fn save(store: &Store, settings: &Settings) -> store::Result<()> {
    let json = serde_json::to_string(settings).expect("settings always serialize");
    store.set_setting(SETTINGS_KEY, &json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto;

    #[test]
    fn older_settings_without_new_fields_still_load() {
        let old: Settings = serde_json::from_str(r#"{"excluded_programs":["A.exe"]}"#).unwrap();
        assert_eq!(old.excluded_programs, ["A.exe"]);
        assert_eq!(old.shortcut, DEFAULT_SHORTCUT);
        assert_eq!(old.image_limit_days, None, "nothing is removed unless asked");
        assert_eq!(old.theme, "original", "updating does not change the look");
    }

    #[test]
    fn defaults_then_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let key = crypto::load_or_create(dir.path(), false).unwrap();
        let store = Store::open(dir.path(), &key).unwrap();
        let mut settings = load(&store).unwrap();
        assert_eq!(settings, Settings::default());

        settings.excluded_programs.push("MiBoveda.exe".into());
        save(&store, &settings).unwrap();
        assert_eq!(load(&store).unwrap(), settings);
    }

    #[test]
    fn programs_are_cleaned() {
        let typed = [" MiBoveda ", "\"Otra.EXE\"", "miboveda.exe", "", "C:\\x\\y.exe"].map(String::from);
        assert_eq!(clean_programs(&typed), ["MiBoveda.exe", "Otra.EXE"]);
    }

    #[test]
    fn exclusion_ignores_case() {
        let settings = Settings::default();
        assert!(settings.is_excluded("keepassxc.EXE"));
        assert!(settings.is_excluded("1password.exe"));
        assert!(!settings.is_excluded("notepad.exe"));
    }

    #[test]
    fn unknown_or_missing_fields_use_defaults() {
        let parsed: Settings = serde_json::from_str(r#"{"future_option": true}"#).unwrap();
        assert_eq!(parsed, Settings::default());
    }
}
