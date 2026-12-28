//! The global shortcut: reading it, showing it and registering it with Windows.
//! Saved as `Ctrl+Shift+KeyV`: modifiers plus the name of a key.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: VIRTUAL_KEY,
}

/// Saved name, flag and what is shown in English.
const MODIFIERS: [(&str, HOT_KEY_MODIFIERS, &str); 4] =
    [("Ctrl", MOD_CONTROL, "Ctrl"), ("Alt", MOD_ALT, "Alt"), ("Shift", MOD_SHIFT, "Shift"), ("Super", MOD_WIN, "Windows")];

/// Keys besides letters, digits, F1–F24 and the numeric pad: saved name, key and what
/// is shown in English (empty: the character that the keyboard layout puts there).
const KEYS: &[(&str, VIRTUAL_KEY, &str)] = &[
    ("Space", VK_SPACE, "Space"),
    ("Enter", VK_RETURN, "Enter"),
    ("Tab", VK_TAB, "Tab"),
    ("Backspace", VK_BACK, "Backspace"),
    ("Insert", VK_INSERT, "Insert"),
    ("Delete", VK_DELETE, "Del"),
    ("Home", VK_HOME, "Home"),
    ("End", VK_END, "End"),
    ("PageUp", VK_PRIOR, "Page Up"),
    ("PageDown", VK_NEXT, "Page Down"),
    ("ArrowLeft", VK_LEFT, "←"),
    ("ArrowUp", VK_UP, "↑"),
    ("ArrowRight", VK_RIGHT, "→"),
    ("ArrowDown", VK_DOWN, "↓"),
    ("PrintScreen", VK_SNAPSHOT, "Print Screen"),
    ("Pause", VK_PAUSE, "Pause"),
    ("ScrollLock", VK_SCROLL, "Scroll Lock"),
    ("NumpadAdd", VK_ADD, "Num +"),
    ("NumpadSubtract", VK_SUBTRACT, "Num -"),
    ("NumpadMultiply", VK_MULTIPLY, "Num *"),
    ("NumpadDivide", VK_DIVIDE, "Num /"),
    ("NumpadDecimal", VK_DECIMAL, "Num ."),
    ("Equal", VK_OEM_PLUS, ""),
    ("Comma", VK_OEM_COMMA, ""),
    ("Minus", VK_OEM_MINUS, ""),
    ("Period", VK_OEM_PERIOD, ""),
    ("Semicolon", VK_OEM_1, ""),
    ("Slash", VK_OEM_2, ""),
    ("Backquote", VK_OEM_3, ""),
    ("BracketLeft", VK_OEM_4, ""),
    ("Backslash", VK_OEM_5, ""),
    ("BracketRight", VK_OEM_6, ""),
    ("Quote", VK_OEM_7, ""),
    ("IntlBackslash", VK_OEM_102, ""),
];

impl Shortcut {
    pub fn parse(text: &str) -> Option<Shortcut> {
        let mut modifiers = HOT_KEY_MODIFIERS(0);
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            let modifier = MODIFIERS.iter().find(|(name, ..)| {
                name.eq_ignore_ascii_case(part) || (*name == "Ctrl" && part.eq_ignore_ascii_case("Control"))
            });
            match modifier {
                Some((_, flag, _)) if key.is_none() => modifiers |= *flag,
                None if key.is_none() => key = Some(parse_key(part)?),
                _ => return None,
            }
        }
        // Without a modifier it would take a key away from every program.
        (modifiers.0 != 0).then_some(Shortcut { modifiers, key: key? })
    }

    /// Only keys that can be saved and read back.
    pub fn from_keys(modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) -> Option<Shortcut> {
        (modifiers.0 != 0 && key_name(key).is_some()).then_some(Shortcut { modifiers, key })
    }

    pub fn save(&self) -> String {
        self.join("+", |(name, _, _)| name, key_name(self.key).unwrap_or_default())
    }

    /// `Ctrl + Mayús + V`
    pub fn label(&self) -> String {
        self.join(" + ", |(saved, _, english)| shown(saved, english), key_label(self.key))
    }

    fn join(
        &self,
        separator: &str,
        name: impl Fn((&'static str, HOT_KEY_MODIFIERS, &'static str)) -> &'static str,
        key: String,
    ) -> String {
        let mut parts: Vec<String> =
            MODIFIERS.iter().filter(|m| self.modifiers.contains(m.1)).map(|m| name(*m).to_string()).collect();
        parts.push(key);
        parts.join(separator)
    }

    /// Windows sends `WM_HOTKEY` with `id` to `window`. Fails if another program has it.
    pub fn register(&self, window: HWND, id: i32) -> bool {
        unsafe { RegisterHotKey(Some(window), id, self.modifiers | MOD_NOREPEAT, self.key.0 as u32) }.is_ok()
    }
}

pub fn unregister(window: HWND, id: i32) {
    let _ = unsafe { UnregisterHotKey(Some(window), id) };
}

fn parse_key(name: &str) -> Option<VIRTUAL_KEY> {
    let upper = name.to_ascii_uppercase();
    let single = upper.strip_prefix("KEY").or(upper.strip_prefix("DIGIT")).unwrap_or(&upper);
    if let [c] = single.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        return Some(VIRTUAL_KEY(*c as u16));
    }
    let number = |prefix: &str| upper.strip_prefix(prefix).and_then(|n| n.parse::<u16>().ok());
    if let Some(n @ 1..=24) = number("F") {
        return Some(VIRTUAL_KEY(VK_F1.0 + n - 1));
    }
    if let Some(n @ 0..=9) = number("NUMPAD") {
        return Some(VIRTUAL_KEY(VK_NUMPAD0.0 + n));
    }
    KEYS.iter().find(|(n, ..)| n.eq_ignore_ascii_case(name)).map(|k| k.1)
}

fn key_name(key: VIRTUAL_KEY) -> Option<String> {
    match key.0 {
        c @ 0x41..=0x5a => Some(format!("Key{}", c as u8 as char)),
        c @ 0x30..=0x39 => Some(format!("Digit{}", c as u8 as char)),
        f @ 0x70..=0x87 => Some(format!("F{}", f - 0x6f)),
        n @ 0x60..=0x69 => Some(format!("Numpad{}", n - 0x60)),
        _ => KEYS.iter().find(|k| k.1 == key).map(|k| k.0.to_string()),
    }
}

/// The name of a key in the language of the app.
fn shown(saved: &str, english: &'static str) -> &'static str {
    lang::text().keys.iter().find(|(name, _)| *name == saved).map_or(english, |(_, label)| label)
}

fn key_label(key: VIRTUAL_KEY) -> String {
    match key.0 {
        c @ (0x30..=0x39 | 0x41..=0x5a) => (c as u8 as char).to_string(),
        n @ 0x60..=0x69 => format!("Num {}", n - 0x60),
        _ => match KEYS.iter().find(|k| k.1 == key) {
            Some((name, _, "")) => {
                // The high bit marks dead keys such as ´.
                let c = unsafe { MapVirtualKeyW(key.0 as u32, MAPVK_VK_TO_CHAR) } & 0x7fff_ffff;
                char::from_u32(c).filter(|c| !c.is_control()).map_or(name.to_string(), |c| c.to_uppercase().collect())
            }
            Some((saved, _, english)) => shown(saved, english).to_string(),
            None => key_name(key).unwrap_or_default(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_earlier_versions_saved() {
        let v = Shortcut { modifiers: MOD_CONTROL | MOD_SHIFT, key: VK_V };
        for text in ["Ctrl+Shift+V", "Ctrl+Shift+KeyV", "shift+control+keyv"] {
            assert_eq!(Shortcut::parse(text), Some(v), "{text}");
        }
        assert_eq!(v.save(), "Ctrl+Shift+KeyV");
        assert_eq!(v.label(), "Ctrl + Mayús + V");
        lang::with("en", || assert_eq!(v.label(), "Ctrl + Shift + V"));
    }

    #[test]
    fn translated_keys_exist() {
        for (name, label) in lang::ALL.iter().flat_map(|t| t.keys) {
            let known = MODIFIERS.iter().any(|m| m.0 == *name) || KEYS.iter().any(|k| k.0 == *name);
            assert!(known && !label.is_empty(), "{name}");
        }
        let delete = Shortcut { modifiers: MOD_WIN, key: VK_DELETE };
        assert_eq!(delete.label(), "Windows + Supr");
        lang::with("en", || assert_eq!(delete.label(), "Windows + Del"));
    }

    #[test]
    fn every_key_survives_saving() {
        for code in 0..=0xffu16 {
            if let Some(s) = Shortcut::from_keys(MOD_ALT | MOD_WIN, VIRTUAL_KEY(code)) {
                assert_eq!(Shortcut::parse(&s.save()), Some(s), "{}", s.save());
                assert!(!s.label().ends_with("+ "), "{}", s.save());
            }
        }
    }

    #[test]
    fn rejects_incomplete_shortcuts() {
        for text in ["", "V", "F5", "Ctrl", "Ctrl+Shift", "Ctrl+V+C", "Ctrl+Nada", "V+Ctrl", "Ctrl+F25"] {
            assert_eq!(Shortcut::parse(text), None, "{text}");
        }
        assert_eq!(Shortcut::from_keys(HOT_KEY_MODIFIERS(0), VK_V), None);
        assert_eq!(Shortcut::from_keys(MOD_CONTROL, VK_CONTROL), None);
    }
}
