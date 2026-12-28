//! The looks the user can choose in Ajustes. Every theme keeps the colour family of
//! each drawer, so changing it does not mean learning the drawers again.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

use super::drawers::{DRAWERS, INK, Rgb, WHITE};

/// Colours while a drawer is open, and of its tab while it is not.
pub struct Colors {
    pub tab: Rgb,
    pub icon: Rgb,
    /// The count under the icon of a closed drawer.
    pub number: Rgb,
    pub back: Rgb,
    pub ink: Rgb,
    pub title: Rgb,
    /// Selected row, current month and messages.
    pub selected: Rgb,
    pub on_selected: Rgb,
}

pub struct Theme {
    /// Saved in the settings. Never change it.
    pub id: &'static str,
    pub name: &'static str,
    /// Same order as [`DRAWERS`].
    pub drawers: [Colors; DRAWERS.len()],
    /// Shadow of the open drawer over the other tabs: colour and strength.
    pub shade: (Rgb, f32),
    /// Strength of the scroll track, in the colour of the text.
    pub track: f32,
    /// Months that can be chosen.
    pub cell: (Rgb, f32),
    /// Ring around colour samples.
    pub ring: (Rgb, f32),
    /// Space at the sides of the selected row, and its corner radius.
    pub row: (f32, f32),
    /// Tab of the open drawer when it does not merge with the list: background and icon.
    pub active_tab: Option<(Rgb, Rgb)>,
    /// Line between the tabs and the list.
    pub separator: Option<Rgb>,
    /// Border of the window; `None` leaves the one of Windows.
    pub border: Option<Rgb>,
}

/// The whole drawer in one colour.
const fn full(back: Rgb, ink: Rgb, selected: Rgb, on_selected: Rgb) -> Colors {
    Colors { tab: back, icon: ink, number: ink, back, ink, title: ink, selected, on_selected }
}

const fn original(back: Rgb) -> Colors {
    full(back, INK, INK, WHITE)
}

const fn noche(back: Rgb, accent: Rgb) -> Colors {
    const LIGHT: Rgb = 0xf1f1f6;
    Colors {
        tab: back,
        icon: accent,
        number: LIGHT,
        back,
        ink: LIGHT,
        title: accent,
        selected: accent,
        on_selected: 0x17171d,
    }
}

const fn lienzo(accent: Rgb) -> Colors {
    const DARK: Rgb = 0x1c1c21;
    Colors {
        tab: 0xf3f3f1,
        icon: accent,
        number: DARK,
        back: WHITE,
        ink: DARK,
        title: accent,
        selected: accent,
        on_selected: WHITE,
    }
}

const fn vivo(back: Rgb) -> Colors {
    full(back, WHITE, WHITE, 0x15141b)
}

const fn contraste(icon: Rgb) -> Colors {
    Colors { icon, ..full(0x000000, WHITE, 0xffe14d, 0x000000) }
}

const fn tintes(back: Rgb) -> Colors {
    full(back, 0x2b1410, 0x45161f, 0xfdf1df)
}

static THEMES: [Theme; 6] = [
    Theme {
        id: "original",
        name: "Original",
        drawers: [
            original(0xe9ebee),
            original(0xf9c3dc),
            original(0xc3dafc),
            original(0xffd0c4),
            original(0xffe48f),
            original(0xbfe8c4),
            original(0xb9e6e4),
        ],
        shade: (INK, 0.45),
        track: 0.14,
        cell: (WHITE, 0.55),
        ring: (WHITE, 1.0),
        row: (0.0, 0.0),
        active_tab: None,
        separator: None,
        border: None,
    },
    Theme {
        id: "noche",
        name: "Noche",
        drawers: [
            noche(0x1d1d24, 0xd9dce6),
            noche(0x36202d, 0xffaed2),
            noche(0x1a2a40, 0xa9cdff),
            noche(0x3a231d, 0xffb9a4),
            noche(0x342c14, 0xffdf73),
            noche(0x1b3122, 0xa3e6ad),
            noche(0x16302f, 0x9be3df),
        ],
        shade: (0x000000, 0.5),
        track: 0.16,
        cell: (WHITE, 0.1),
        ring: (WHITE, 1.0),
        row: (0.0, 0.0),
        active_tab: None,
        separator: None,
        border: Some(0x3d3d47),
    },
    Theme {
        id: "lienzo",
        name: "Lienzo",
        drawers: [
            lienzo(0x3c3f4a),
            lienzo(0xb8286f),
            lienzo(0x1f5fc4),
            lienzo(0xb8401f),
            lienzo(0x806000),
            lienzo(0x237a3a),
            lienzo(0x0b7276),
        ],
        shade: (0x1c1c21, 0.0),
        track: 0.1,
        cell: (0x1c1c21, 0.06),
        ring: (0x1c1c21, 0.3),
        row: (9.0, 9.0),
        active_tab: None,
        separator: None,
        border: None,
    },
    Theme {
        id: "vivo",
        name: "Vivo",
        drawers: [
            vivo(0x343746),
            vivo(0xcc1f66),
            vivo(0x1d5be0),
            vivo(0xc93a14),
            vivo(0x8f5a00),
            vivo(0x0c7a3e),
            vivo(0x04757f),
        ],
        shade: (0x000000, 0.28),
        track: 0.28,
        cell: (0x000000, 0.18),
        ring: (WHITE, 1.0),
        row: (0.0, 0.0),
        active_tab: None,
        separator: None,
        border: None,
    },
    Theme {
        id: "contraste",
        name: "Contraste",
        drawers: [
            contraste(0xffffff),
            contraste(0xff9ccb),
            contraste(0x8fc2ff),
            contraste(0xffab91),
            contraste(0xffe14d),
            contraste(0x86ef98),
            contraste(0x7fe9e4),
        ],
        shade: (0x000000, 0.0),
        track: 0.35,
        cell: (WHITE, 0.2),
        ring: (WHITE, 1.0),
        row: (0.0, 0.0),
        active_tab: Some((WHITE, 0x000000)),
        separator: Some(WHITE),
        border: Some(WHITE),
    },
    Theme {
        id: "tintes",
        name: "Tintes",
        drawers: [
            tintes(0xd9cbb3),
            tintes(0xdc948f),
            tintes(0x93b0c6),
            tintes(0xe29a6c),
            tintes(0xdcb44f),
            tintes(0xa5b67d),
            tintes(0x86b3a6),
        ],
        shade: (0x2b1410, 0.42),
        track: 0.2,
        cell: (WHITE, 0.35),
        ring: (WHITE, 1.0),
        row: (0.0, 0.0),
        active_tab: None,
        separator: None,
        border: None,
    },
];

/// «Noche» while Windows is in dark mode, «Original» otherwise.
pub const AUTOMATIC: &str = "automatico";
pub const DEFAULT: &str = "original";

/// Id and name of every choice, in the order of Ajustes.
pub fn choices() -> impl ExactSizeIterator<Item = (&'static str, &'static str)> {
    (0..THEMES.len() + 1).map(|i| match i.checked_sub(1) {
        None => (AUTOMATIC, "Automático"),
        Some(i) => (THEMES[i].id, THEMES[i].name),
    })
}

/// The themes a choice stands for: day and night for the automatic one.
pub fn shown_by(id: &str) -> (&'static Theme, &'static Theme) {
    if id == AUTOMATIC {
        return (find(DEFAULT), find("noche"));
    }
    (find(id), find(id))
}

/// The theme to draw with now. An unknown id (from a later version) is «Original».
pub fn resolve(id: &str) -> &'static Theme {
    let (day, night) = shown_by(id);
    if id == AUTOMATIC && windows_is_dark() { night } else { day }
}

pub fn find(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

fn windows_is_dark() -> bool {
    let mut light = 1u32;
    let mut len = size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut len),
        )
    };
    read == ERROR_SUCCESS && light == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast ratio.
    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let light = |c: Rgb| {
            let part = |shift: u32| {
                let v = (c >> shift & 0xff) as f64 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_text_can_be_read() {
        for theme in &THEMES {
            for (c, drawer) in theme.drawers.iter().zip(&DRAWERS) {
                let place = format!("{} / {}", theme.name, drawer.name);
                assert!(contrast(c.ink, c.back) >= 4.5, "text: {place}");
                assert!(contrast(c.title, c.back) >= 4.5, "title: {place}");
                assert!(contrast(c.number, c.tab) >= 4.5, "number: {place}");
                assert!(contrast(c.icon, c.tab) >= 3.0, "icon: {place}");
                assert!(contrast(c.on_selected, c.selected) >= 4.5, "selected text: {place}");
                assert!(contrast(c.selected, c.back) >= 3.0, "selected row: {place}");
            }
        }
    }

    #[test]
    fn choices_resolve_to_their_theme() {
        let ids: Vec<&str> = choices().map(|(id, _)| id).collect();
        assert_eq!(ids, [AUTOMATIC, "original", "noche", "lienzo", "vivo", "contraste", "tintes"]);
        for id in &ids[1..] {
            assert_eq!(resolve(id).id, *id);
        }
        assert_eq!(resolve("del futuro").id, DEFAULT);
        assert!(["original", "noche"].contains(&resolve(AUTOMATIC).id));
    }
}
