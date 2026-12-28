//! Names, icons and texts of the drawers (their colours are in `theme`).
//! «Favoritos» is a mark on the items, not a kind of content.

use crate::classify::Drawer;

/// `0xRRGGBB`.
pub type Rgb = u32;

pub const INK: Rgb = 0x23222b;
pub const WHITE: Rgb = 0xffffff;

pub struct DrawerInfo {
    /// `None` is «Todo» and «Favoritos», which hold items of every drawer.
    pub id: Option<Drawer>,
    pub name: &'static str,
    /// SVG path data on a 20 × 20 grid.
    pub icon: &'static str,
    /// Shown when the drawer is empty but the history is not.
    pub empty: &'static str,
}

/// Position of «Favoritos» in [`DRAWERS`].
pub const FAVORITES: usize = 1;

pub const DRAWERS: [DrawerInfo; 7] = [
    DrawerInfo { id: None, name: "Todo", icon: "M3 5h14M3 10h14M3 15h14", empty: "" },
    DrawerInfo {
        id: None,
        name: "Favoritos",
        icon: STAR_ICON,
        empty: "Aún no tienes favoritos. Para añadir uno, haz clic derecho sobre cualquier elemento, o selecciónalo y pulsa Ctrl+D.",
    },
    DrawerInfo {
        id: Some(Drawer::Links),
        name: "Enlaces",
        icon: "M8.5 11.5l3-3M7 9l-2.5 2.5a3 3 0 0 0 4.2 4.2L11 13.5M13 11l2.5-2.5a3 3 0 0 0-4.2-4.2L9 6.5",
        empty: "Todavía no has copiado enlaces.",
    },
    DrawerInfo {
        id: Some(Drawer::Texts),
        name: "Textos",
        icon: "M4 5h12M10 5v11M7.5 16h5",
        empty: "Todavía no has copiado textos.",
    },
    DrawerInfo {
        id: Some(Drawer::Code),
        name: "Código",
        icon: "M7 5l-4 5 4 5M13 5l4 5-4 5",
        empty: "Todavía no has copiado código.",
    },
    DrawerInfo {
        id: Some(Drawer::Commands),
        name: "Comandos",
        icon: "M4 5l5 5-5 5M10.5 15.5H17",
        empty: "Todavía no has copiado comandos.",
    },
    DrawerInfo {
        id: Some(Drawer::Images),
        name: "Imágenes",
        icon: "M3 4h14v12H3zM3.5 14l4-4.5 3 3 2.5-2.5 3.5 4",
        empty: "Todavía no has copiado imágenes.",
    },
];

pub const STAR_ICON: &str = "M10 3l2.2 4.5 4.9.7-3.6 3.5.9 4.9L10 14.3l-4.4 2.3.9-4.9L2.9 8.2l4.9-.7z";
pub const SEARCH_ICON: &str = "M3 8.5a5.5 5.5 0 0 1 11 0a5.5 5.5 0 0 1-11 0zM12.5 12.5L17 17";
pub const CLOSE_ICON: &str = "M5.5 5.5l9 9M14.5 5.5l-9 9";
pub const CHEVRON_ICON: &str = "M6 8l4 4 4-4";

pub const DELETED: &str = "Elemento borrado";
pub const FAVORITE_ADDED: &str = "Añadido a Favoritos";
pub const FAVORITE_REMOVED: &str = "Quitado de Favoritos";
pub const UNDO: &str = "Deshacer";
pub const COPIED_ONLY: &str = "Copiado. Pégalo con Ctrl+V";
pub const NO_RESULTS: &str = "Nada coincide en este cajón. Mira los números de la izquierda.";
pub const HISTORY_EMPTY: &str = "Aún no hay nada guardado. Copia algo y aparecerá aquí.";
