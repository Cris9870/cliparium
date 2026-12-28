//! State of the main window and what every key and click does. No Windows calls:
//! what must happen outside comes back as [`Action`]s, so all of it can be tested.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use super::drawers::{self, DRAWERS, FAVORITES};
use super::format::LocalTime;
use super::geometry::{Geometry, ROW_HEIGHT, TEXT_ROW_HEIGHT};
use super::months::Months;
use super::theme::{self, Theme};
use crate::classify::Drawer;
use crate::clipboard::now_ms;
use crate::lang::text;
use crate::maintenance::UNDO_MS;
use crate::store::{Counts, Filter, ItemView, Search, Store};

pub const WIDTH: f64 = 366.0;
pub const HEIGHT: f64 = 510.0;
pub const RAIL_WIDTH: f64 = 54.0;
pub const HEADER_HEIGHT: f64 = 46.0;
pub const LIST_WIDTH: f64 = WIDTH - RAIL_WIDTH;
pub const LIST_HEIGHT: f64 = HEIGHT - HEADER_HEIGHT;
pub const SIDE: f64 = 16.0;
/// Scroll track: distance from the top and bottom of the list, and marker height.
pub const TRACK_INSET: f64 = 4.0;
pub const MARKER_HEIGHT: f64 = 26.0;
pub const TOAST_HEIGHT: f64 = 42.0;

const PAGE: u64 = 50;
/// Pages kept in memory; the ones far from the screen are let go.
const MAX_PAGES: usize = 24;
/// How long a message with nothing to undo stays.
const NOTICE_MS: u32 = 1800;
/// How long «Copiado. Pégalo con Ctrl+V» stays before the window closes.
const COPIED_MS: u32 = 1800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Enter,
    Delete,
    Escape,
    Tab { back: bool },
    Undo,
    /// Ctrl+D: adds to «Favoritos», or takes out.
    Favorite,
}

/// What the window must do after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Paste(i64),
    /// Close the window and give the focus back.
    Hide,
    /// Empty the search box.
    ClearSearchBox,
    /// Call [`Panel::toast_expired`] after this many milliseconds.
    ToastTimer(u32),
    /// An item was deleted: make it final once it can no longer be undone.
    PurgeLater,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Drawer(usize),
    OpenSearch,
    CloseSearch,
    /// The rest of the header: moves the window.
    Header,
    GroupTitle,
    Item(u64),
    ScrollTrack,
    /// The month picker; `Some` on a month with items.
    Month(Option<usize>),
    Undo,
    Nothing,
}

/// What «Deshacer» brings back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undo {
    Delete(i64),
    /// Back to «Favoritos», where it was.
    Unfavorite { id: i64, at: i64 },
}

/// The item a menu is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItem {
    pub id: i64,
    pub drawer: Drawer,
    pub favorite: bool,
    /// The menu opens in «Favoritos», where Supr only takes the item out.
    pub in_favorites: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Toast {
    pub text: &'static str,
    pub undo: Option<Undo>,
    closes_window: bool,
}

impl Toast {
    /// Nothing to undo, and the window stays.
    pub fn notice(text: &'static str) -> Toast {
        Toast { text, undo: None, closes_window: false }
    }
}

pub struct Panel {
    store: Arc<Mutex<Store>>,
    /// Position in [`DRAWERS`].
    pub current: usize,
    pub theme: &'static Theme,
    pub counts: Counts,
    pub search_open: bool,
    query: String,
    pub geometry: Geometry,
    pages: HashMap<u64, Vec<ItemView>>,
    pub selected: u64,
    pub scroll: f64,
    /// Where a wheel movement is heading; equals `scroll` when still.
    scroll_target: f64,
    pub empty_text: &'static str,
    pub months: Option<Months>,
    pub toast: Option<Toast>,
    pressed: Option<Hit>,
}

impl Panel {
    pub fn new(store: Arc<Mutex<Store>>) -> Panel {
        Panel {
            store,
            current: 0,
            theme: theme::find(theme::DEFAULT),
            counts: Counts::default(),
            search_open: false,
            query: String::new(),
            geometry: Geometry::default(),
            pages: HashMap::new(),
            selected: 0,
            scroll: 0.0,
            scroll_target: 0.0,
            empty_text: "",
            months: None,
            toast: None,
            pressed: None,
        }
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    fn filter(&self) -> Filter {
        Filter {
            drawer: DRAWERS[self.current].id,
            favorites: self.current == FAVORITES,
            search: Search::new(&self.query),
        }
    }

    /// Number under the icon of drawer `index`.
    pub fn count(&self, index: usize) -> u64 {
        match DRAWERS[index].id {
            None if index == FAVORITES => self.counts.favorites,
            None => self.counts.total,
            Some(d) => Drawer::ALL.iter().position(|&x| x == d).map_or(0, |i| self.counts.by_drawer[i]),
        }
    }

    // ------------------------------------------------------------ loading

    /// Every opening starts in «Todo», at the top, with the latest copy selected.
    pub fn reset(&mut self) {
        self.toast = None;
        self.pressed = None;
        self.current = 0;
        self.search_open = false;
        self.query.clear();
        self.load(true, None);
    }

    /// Something was copied or removed elsewhere: the selection stays on its item.
    pub fn refresh(&mut self) {
        let keep = self.selected_item().map(|i| i.id);
        self.load(false, keep);
    }

    fn load(&mut self, reset_scroll: bool, keep: Option<i64>) {
        let filter = self.filter();
        let (overview, kept) = {
            let store = self.store();
            (store.overview(&filter), keep.and_then(|id| store.index_of(&filter, id).ok().flatten()))
        };
        self.pages.clear();
        self.months = None;
        let drawer = &DRAWERS[self.current];
        let Ok(overview) = overview else {
            self.geometry = Geometry::default();
            self.empty_text = text().history_unreadable;
            return;
        };
        self.counts = overview.counts;
        self.empty_text = if overview.history_total == 0 {
            text().history_empty
        } else if !filter.search.is_empty() {
            text().no_results
        } else {
            drawers::empty(self.current)
        };
        let row = if drawer.id == Some(Drawer::Texts) { TEXT_ROW_HEIGHT } else { ROW_HEIGHT };
        self.geometry = Geometry::new(overview.layout, drawer.id == Some(Drawer::Images), row);
        let wanted = kept.unwrap_or(if reset_scroll { 0 } else { self.selected });
        self.selected = wanted.min(self.geometry.total.saturating_sub(1));
        self.scroll_to(if reset_scroll { 0.0 } else { self.scroll });
        if !reset_scroll {
            self.ensure_visible();
        }
        self.fetch_visible();
    }

    /// Loads the pages of the items on screen. Call before drawing.
    pub fn fetch_visible(&mut self) {
        let Some((first, last)) = self.geometry.visible(self.scroll, self.scroll + LIST_HEIGHT) else { return };
        let (first, last) = (first / PAGE, last / PAGE);
        if self.pages.len() > MAX_PAGES {
            let near = first.saturating_sub(2)..=last + 2;
            self.pages.retain(|page, _| near.contains(page));
        }
        for page in first..=last {
            self.fetch(page);
        }
    }

    fn fetch(&mut self, page: u64) {
        if self.pages.contains_key(&page) {
            return;
        }
        let items = self.store().items(&self.filter(), page * PAGE, PAGE);
        if let Ok(items) = items {
            self.pages.insert(page, items);
        }
    }

    pub fn item(&self, index: u64) -> Option<&ItemView> {
        self.pages.get(&(index / PAGE))?.get((index % PAGE) as usize)
    }

    /// The selection may be off screen, where nothing is loaded yet.
    fn selected_item(&mut self) -> Option<&ItemView> {
        if self.selected < self.geometry.total {
            self.fetch(self.selected / PAGE);
        }
        self.item(self.selected)
    }

    // ------------------------------------------------------------ list

    pub fn max_scroll(&self) -> f64 {
        (self.geometry.height - LIST_HEIGHT).max(0.0)
    }

    fn scroll_to(&mut self, y: f64) {
        self.scroll = y.clamp(0.0, self.max_scroll());
        self.scroll_target = self.scroll;
    }

    pub fn select(&mut self, index: u64) {
        if self.geometry.total == 0 {
            return;
        }
        self.selected = index.min(self.geometry.total - 1);
        self.ensure_visible();
    }

    fn ensure_visible(&mut self) {
        if self.geometry.total == 0 {
            return;
        }
        let item = self.geometry.item(self.selected);
        let block = &self.geometry.blocks[self.geometry.block_index(self.selected)];
        // The first item of a group brings its title into view too.
        let top = if self.selected == block.start { block.header_top } else { item.top };
        let bottom = item.top + item.height;
        if top < self.scroll {
            self.scroll_to(top);
        } else if bottom > self.scroll + LIST_HEIGHT {
            self.scroll_to(bottom - LIST_HEIGHT);
        }
    }

    fn move_selection(&mut self, down: bool) {
        if self.geometry.total == 0 {
            return;
        }
        let next = if self.geometry.grid {
            self.geometry.grid_step(self.selected, down)
        } else if down {
            self.selected + 1
        } else {
            self.selected.saturating_sub(1)
        };
        self.select(next);
    }

    /// Puts group `index` at the top of the screen and selects its first item.
    fn jump_to_group(&mut self, index: usize) {
        let Some(block) = self.geometry.blocks.get(index) else { return };
        let (start, top) = (block.start, block.header_top);
        self.selected = start;
        self.scroll_to(top);
    }

    /// First and last item on screen, counting from 1.
    pub fn visible_range(&self) -> Option<(u64, u64)> {
        self.geometry.visible(self.scroll, self.scroll + LIST_HEIGHT).map(|(a, b)| (a + 1, b + 1))
    }

    /// Image files on screen, whose thumbnails are needed.
    pub fn visible_images(&self) -> Vec<String> {
        let Some((first, last)) = self.geometry.visible(self.scroll, self.scroll + LIST_HEIGHT) else {
            return Vec::new();
        };
        (first..=last).filter_map(|i| self.item(i)?.image.clone()).collect()
    }

    // ------------------------------------------------------------ scrolling

    /// Moves the list, or the month picker, by `delta` pixels. Returns whether
    /// [`Panel::scroll_step`] must be called until it returns false.
    pub fn wheel(&mut self, delta: f64, smooth: bool) -> bool {
        if let Some(months) = &mut self.months {
            months.scroll_by(delta, LIST_HEIGHT);
            return false;
        }
        let target = (self.scroll_target + delta).clamp(0.0, self.max_scroll());
        if smooth {
            self.scroll_target = target;
        } else {
            self.scroll_to(target);
        }
        self.scroll != self.scroll_target
    }

    /// One frame of a smooth wheel movement.
    pub fn scroll_step(&mut self) -> bool {
        let rest = self.scroll_target - self.scroll;
        if rest.abs() < 1.0 {
            self.scroll = self.scroll_target;
        } else {
            self.scroll += rest * 0.35;
        }
        self.scroll != self.scroll_target
    }

    /// Top of the scroll marker inside the list, if there is anything to scroll.
    pub fn marker_top(&self) -> Option<f64> {
        let max = self.max_scroll();
        (max > 1.0).then_some(TRACK_INSET + self.scroll / max * (LIST_HEIGHT - 2.0 * TRACK_INSET - MARKER_HEIGHT))
    }

    /// Dragging the scroll marker: its centre follows the mouse.
    fn drag_marker(&mut self, y: f64) {
        let travel = LIST_HEIGHT - 2.0 * TRACK_INSET - MARKER_HEIGHT;
        let at = (y - HEADER_HEIGHT - TRACK_INSET - MARKER_HEIGHT / 2.0) / travel;
        self.scroll_to(at * self.max_scroll());
    }

    // ------------------------------------------------------------ search

    /// The text of the search box changed.
    pub fn typed(&mut self, text: &str) -> Vec<Action> {
        if text == self.query {
            return Vec::new();
        }
        // A space typed with the search closed is not the start of a search.
        if !self.search_open && text.trim().is_empty() {
            return vec![Action::ClearSearchBox];
        }
        self.search_open = true;
        self.query = text.to_string();
        self.load(true, None);
        Vec::new()
    }

    /// Closes the search; the selected item stays selected in the full list.
    fn close_search(&mut self) -> Vec<Action> {
        let keep = self.selected_item().map(|i| i.id);
        let searched = !self.query.trim().is_empty();
        self.search_open = false;
        self.query.clear();
        if searched {
            self.load(false, keep);
        }
        vec![Action::ClearSearchBox]
    }

    pub fn open_drawer(&mut self, index: usize) {
        self.current = index;
        self.load(true, None);
    }

    fn open_months(&mut self) {
        let blocks = &self.geometry.blocks;
        // The group at the top of the screen.
        let current = blocks.partition_point(|b| b.header_top <= self.scroll).saturating_sub(1);
        let now = LocalTime::from_ms(now_ms());
        let mut months = Months::new(blocks, current, (now.year, now.month));
        months.show_current(LIST_HEIGHT);
        self.months = Some(months);
    }

    // ------------------------------------------------------------ keyboard

    /// `None`: the key is for the search box.
    pub fn key(&mut self, key: Key) -> Option<Vec<Action>> {
        if self.months.is_some() {
            // The picker only listens to Esc; the list waits behind it.
            if key == Key::Escape {
                self.months = None;
            }
            return Some(Vec::new());
        }
        let mut actions = Vec::new();
        match key {
            Key::Down => self.move_selection(true),
            Key::Up => self.move_selection(false),
            // With text in the search box these edit it.
            Key::Left | Key::Right | Key::Delete if !self.query.is_empty() => return None,
            Key::Right => self.open_drawer((self.current + 1) % DRAWERS.len()),
            Key::Left => self.open_drawer((self.current + DRAWERS.len() - 1) % DRAWERS.len()),
            Key::PageUp | Key::PageDown => {
                if self.geometry.total > 0 {
                    let group = self.geometry.block_index(self.selected);
                    if key == Key::PageDown {
                        self.jump_to_group(group + 1);
                    } else {
                        self.jump_to_group(group.saturating_sub(1));
                    }
                }
            }
            Key::Enter => actions.extend(self.paste_selected()),
            Key::Delete => {
                if let Some(id) = self.selected_item().map(|i| i.id) {
                    // Out of «Favoritos», but still in the history.
                    actions = if self.current == FAVORITES { self.toggle_favorite(id) } else { self.delete(id) };
                }
            }
            Key::Favorite => {
                if let Some(id) = self.selected_item().map(|i| i.id) {
                    actions = self.toggle_favorite(id);
                }
            }
            // In the image grid, Tab reaches the second column.
            Key::Tab { back } if self.geometry.grid => {
                self.select(if back { self.selected.saturating_sub(1) } else { self.selected + 1 })
            }
            Key::Tab { .. } => {}
            Key::Undo => {
                self.toast.as_ref()?.undo?;
                self.undo();
            }
            Key::Escape if self.search_open => actions = self.close_search(),
            Key::Escape => actions.push(Action::Hide),
        }
        Some(actions)
    }

    fn paste_selected(&mut self) -> Option<Action> {
        self.selected_item().map(|i| Action::Paste(i.id))
    }

    // ------------------------------------------------------------ mouse

    /// What is at a point of the window.
    pub fn hit(&self, x: f64, y: f64) -> Hit {
        if x < 0.0 || y < 0.0 || x >= WIDTH || y >= HEIGHT {
            return Hit::Nothing;
        }
        if x < RAIL_WIDTH {
            return Hit::Drawer(((y / HEIGHT * DRAWERS.len() as f64) as usize).min(DRAWERS.len() - 1));
        }
        if y < HEADER_HEIGHT {
            return match (x >= WIDTH - SIDE - 30.0, self.search_open) {
                (true, true) => Hit::CloseSearch,
                (true, false) => Hit::OpenSearch,
                _ => Hit::Header,
            };
        }
        let (list_x, list_y) = (x - RAIL_WIDTH, y - HEADER_HEIGHT);
        if let Some(toast) = &self.toast {
            let bottom = HEIGHT - SIDE;
            if y >= bottom - TOAST_HEIGHT && y < bottom && list_x >= SIDE && x < WIDTH - SIDE {
                return if toast.undo.is_some() && x >= WIDTH - SIDE - 92.0 { Hit::Undo } else { Hit::Nothing };
            }
        }
        if let Some(months) = &self.months {
            return Hit::Month(months.group_at(list_x, list_y));
        }
        if list_x >= LIST_WIDTH - 12.0 && self.max_scroll() > 1.0 {
            return Hit::ScrollTrack;
        }
        let list_y = list_y + self.scroll;
        if self.geometry.header_at(list_y).is_some() {
            return Hit::GroupTitle;
        }
        self.geometry.item_at(list_x, list_y).map_or(Hit::Nothing, Hit::Item)
    }

    /// Left button down. Items paste when the button comes up on the same row.
    pub fn press(&mut self, x: f64, y: f64) -> Vec<Action> {
        let hit = self.hit(x, y);
        self.pressed = Some(hit);
        match hit {
            Hit::Drawer(index) => self.open_drawer(index),
            Hit::OpenSearch => self.search_open = true,
            Hit::CloseSearch => return self.close_search(),
            // A row cut by the edge must not move under the mouse before the release.
            Hit::Item(index) => self.selected = index,
            Hit::ScrollTrack => self.drag_marker(y),
            _ => {}
        }
        Vec::new()
    }

    /// The header is held: the window follows the mouse until the button comes up.
    pub fn moving_window(&self) -> bool {
        self.pressed == Some(Hit::Header)
    }

    /// Mouse moved with no button down, or the list moved under it: the item there gets
    /// selected. Returns whether the selection changed.
    pub fn hover(&mut self, x: f64, y: f64) -> bool {
        match self.hit(x, y) {
            // Like `press`, never scrolls: a row cut by the edge stays where it is.
            Hit::Item(index) if self.pressed.is_none() && index != self.selected => {
                self.selected = index;
                true
            }
            _ => false,
        }
    }

    /// Mouse moved with the left button down.
    pub fn drag(&mut self, y: f64) -> bool {
        let dragging = self.pressed == Some(Hit::ScrollTrack);
        if dragging {
            self.drag_marker(y);
        }
        dragging
    }

    pub fn release(&mut self, x: f64, y: f64) -> Vec<Action> {
        let pressed = self.pressed.take();
        if pressed != Some(self.hit(x, y)) {
            return Vec::new();
        }
        match pressed {
            Some(Hit::Item(_)) => return self.paste_selected().into_iter().collect(),
            Some(Hit::GroupTitle) => self.open_months(),
            Some(Hit::Month(Some(group))) => {
                self.months = None;
                self.jump_to_group(group);
            }
            Some(Hit::Undo) => self.undo(),
            _ => {}
        }
        Vec::new()
    }

    /// Right button: selects the item and returns it for the menu.
    pub fn context_item(&mut self, x: f64, y: f64) -> Option<MenuItem> {
        let Hit::Item(index) = self.hit(x, y) else { return None };
        self.selected = index;
        self.menu_item()
    }

    /// The selected item, for the menu key.
    pub fn menu_item(&mut self) -> Option<MenuItem> {
        if self.months.is_some() {
            return None;
        }
        let in_favorites = self.current == FAVORITES;
        let item = self.selected_item()?;
        Some(MenuItem { id: item.id, drawer: Drawer::from_id(item.drawer)?, favorite: item.favorite, in_favorites })
    }

    // ------------------------------------------------------------ changing items

    /// The next item takes its place, with «Deshacer» for five seconds.
    pub fn delete(&mut self, id: i64) -> Vec<Action> {
        if !self.store().delete(id, now_ms()).unwrap_or(false) {
            return Vec::new();
        }
        self.toast = Some(Toast { text: text().deleted, undo: Some(Undo::Delete(id)), closes_window: false });
        self.load(false, None);
        vec![Action::PurgeLater, Action::ToastTimer(UNDO_MS as u32)]
    }

    fn undo(&mut self) {
        let Some(undo) = self.toast.take().and_then(|t| t.undo) else { return };
        let (id, done) = match undo {
            Undo::Delete(id) => (id, self.store().undo_delete(id)),
            Undo::Unfavorite { id, at } => (id, self.store().set_favorite(id, Some(at))),
        };
        if done.unwrap_or(false) {
            self.load(false, Some(id));
        }
    }

    /// Adds the item at the end of «Favoritos», or takes it out. It stays in its drawer.
    pub fn toggle_favorite(&mut self, id: i64) -> Vec<Action> {
        let changed = {
            let store = self.store();
            store.favorite_at(id).and_then(|before| {
                let done = match before {
                    Some(_) => store.set_favorite(id, None)?,
                    None => store.add_favorite(id, now_ms())?,
                };
                Ok(done.then_some(before))
            })
        };
        let Ok(Some(before)) = changed else { return Vec::new() };
        let (text, undo, ms) = match before {
            Some(at) => (text().favorite_removed, Some(Undo::Unfavorite { id, at }), UNDO_MS as u32),
            None => (text().favorite_added, None, NOTICE_MS),
        };
        self.toast = Some(Toast { text, undo, closes_window: false });
        self.load(false, Some(id));
        vec![Action::ToastTimer(ms)]
    }

    pub fn move_to(&mut self, id: i64, drawer: Drawer) {
        if self.store().move_to(id, drawer).unwrap_or(false) {
            self.load(false, Some(id));
        }
    }

    // ------------------------------------------------------------ toast

    /// The content is on the clipboard, but Ctrl+V could not be sent.
    pub fn copied_only(&mut self) -> Vec<Action> {
        self.toast = Some(Toast { text: text().copied_only, undo: None, closes_window: true });
        vec![Action::ToastTimer(COPIED_MS)]
    }

    pub fn failed(&mut self, text: &'static str) -> Vec<Action> {
        self.toast = Some(Toast::notice(text));
        vec![Action::ToastTimer(COPIED_MS)]
    }

    pub fn toast_expired(&mut self) -> Vec<Action> {
        match self.toast.take() {
            Some(t) if t.closes_window => vec![Action::Hide],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto;
    use crate::store::{ContentKind, NewItem, content_hash, normalize};

    /// `texts` are copied in order, one minute apart, all today or before.
    fn panel(texts: &[(&str, Drawer)]) -> (tempfile::TempDir, Panel) {
        let dir = tempfile::tempdir().unwrap();
        let key = crypto::load_or_create(dir.path(), false).unwrap();
        let store = Store::open(dir.path(), &key).unwrap();
        let start = now_ms() - texts.len() as i64 * 60_000;
        for (i, (text, drawer)) in texts.iter().enumerate() {
            save(&store, text, *drawer, start + i as i64 * 60_000);
        }
        let mut panel = Panel::new(Arc::new(Mutex::new(store)));
        panel.reset();
        (dir, panel)
    }

    fn save(store: &Store, text: &str, drawer: Drawer, at: i64) {
        store
            .save(&NewItem {
                drawer,
                content: text,
                normalized: &normalize(text),
                source_exe: None,
                source_name: None,
                size: drawer.eq(&Drawer::Images).then_some((10, 10)),
                hash: content_hash(ContentKind::Text, text.as_bytes()),
                copied_at: at,
            })
            .unwrap();
    }

    fn preview(p: &mut Panel) -> String {
        p.selected_item().map(|i| i.preview.clone()).unwrap_or_default()
    }

    const FEW: &[(&str, Drawer)] =
        &[("uno", Drawer::Texts), ("git pull", Drawer::Commands), ("café andino", Drawer::Texts)];

    #[test]
    fn opens_on_the_latest_copy() {
        let (_dir, mut p) = panel(FEW);
        assert_eq!((p.current, p.selected, p.scroll), (0, 0, 0.0));
        assert_eq!(preview(&mut p), "café andino");
        assert_eq!((p.count(0), p.count(3), p.count(5)), (3, 2, 1));
    }

    #[test]
    fn arrows_move_and_change_drawer() {
        let (_dir, mut p) = panel(FEW);
        p.key(Key::Up);
        assert_eq!(p.selected, 0);
        for _ in 0..5 {
            p.key(Key::Down);
        }
        assert_eq!(p.selected, 2, "stops at the last one");
        p.key(Key::Left);
        assert_eq!(drawers::name(p.current), "Imágenes", "wraps around");
        assert_eq!(p.empty_text, "Todavía no has copiado imágenes.");
        p.key(Key::Right);
        assert_eq!((p.current, p.selected), (0, 0));
    }

    #[test]
    fn typing_searches_in_every_drawer() {
        let (_dir, mut p) = panel(FEW);
        assert_eq!(p.typed("  "), [Action::ClearSearchBox], "a space does not open the search");
        assert!(!p.search_open);
        assert!(p.typed("ANDINO").is_empty());
        assert!(p.search_open);
        assert_eq!((p.count(0), p.count(3), p.count(5)), (1, 1, 0));
        assert_eq!(p.key(Key::Left), None, "with text, arrows move the text cursor");
        assert_eq!(p.key(Key::Delete), None);
        p.open_drawer(5);
        assert_eq!((p.query(), p.empty_text), ("ANDINO", text().no_results));
    }

    #[test]
    fn escape_closes_months_then_search_then_window() {
        let (_dir, mut p) = panel(FEW);
        p.typed("uno");
        p.open_months();
        assert!(p.months.is_some());
        assert_eq!(p.key(Key::Enter), Some(vec![]), "the list waits behind the picker");
        assert_eq!(p.key(Key::Escape), Some(vec![]));
        assert!(p.months.is_none() && p.search_open);
        assert_eq!(p.key(Key::Escape), Some(vec![Action::ClearSearchBox]));
        assert_eq!(preview(&mut p), "uno", "the selection stays on the item found");
        assert_eq!(p.key(Key::Escape), Some(vec![Action::Hide]));
    }

    #[test]
    fn delete_and_undo() {
        let (_dir, mut p) = panel(FEW);
        assert_eq!(p.key(Key::Undo), None, "nothing to undo: Ctrl+Z is for the search box");
        let actions = p.key(Key::Delete).unwrap();
        assert_eq!(actions, [Action::PurgeLater, Action::ToastTimer(5000)]);
        assert_eq!(preview(&mut p), "git pull", "the next one takes its place");
        assert_eq!(p.count(0), 2);
        p.key(Key::Undo);
        assert_eq!((preview(&mut p).as_str(), p.count(0)), ("café andino", 3));
        assert!(p.toast.is_none());
    }

    #[test]
    fn favorites_are_added_by_hand_and_stay_close() {
        let (_dir, mut p) = panel(FEW);
        p.open_drawer(FAVORITES);
        assert!(p.empty_text.contains("Ctrl+D"));
        assert_eq!(p.key(Key::Favorite), Some(vec![]), "nothing selected");
        p.reset();
        assert_eq!(p.key(Key::Favorite), Some(vec![Action::ToastTimer(NOTICE_MS)]));
        assert!(p.menu_item().unwrap().favorite && !p.menu_item().unwrap().in_favorites);
        p.key(Key::Down);
        p.key(Key::Favorite);
        assert_eq!((preview(&mut p).as_str(), p.count(0), p.count(FAVORITES)), ("git pull", 3, 2));

        p.open_drawer(FAVORITES);
        assert_eq!(preview(&mut p), "café andino", "the first one added goes first");
        // No title: the first row starts at the top.
        assert_eq!(p.hit(100.0, HEADER_HEIGHT + 5.0), Hit::Item(0));
        assert_eq!(p.key(Key::Delete), Some(vec![Action::ToastTimer(5000)]));
        assert_eq!((preview(&mut p).as_str(), p.count(0)), ("git pull", 3), "still in the history");
        p.key(Key::Undo);
        assert_eq!((preview(&mut p).as_str(), p.selected, p.count(FAVORITES)), ("café andino", 0, 2));
    }

    #[test]
    fn pressing_and_releasing_on_a_row_pastes_it() {
        let (_dir, mut p) = panel(FEW);
        // Title 32 px, then rows of 40.
        let y = |row: f64| HEADER_HEIGHT + 32.0 + row * 40.0 + 5.0;
        p.press(100.0, y(1.0));
        assert_eq!(p.selected, 1);
        assert!(p.release(100.0, y(2.0)).is_empty(), "released on another row");
        p.press(100.0, y(1.0));
        let id = p.selected_item().unwrap().id;
        assert_eq!(p.release(120.0, y(1.0)), [Action::Paste(id)]);
        assert_eq!(p.key(Key::Enter), Some(vec![Action::Paste(id)]));
    }

    #[test]
    fn the_selection_follows_the_mouse() {
        let (_dir, mut p) = panel(FEW);
        let y = |row: f64| HEADER_HEIGHT + 32.0 + row * 40.0 + 5.0;
        assert!(p.hover(100.0, y(1.0)));
        assert_eq!(preview(&mut p), "git pull");
        assert!(!p.hover(140.0, y(1.0)), "same row: nothing to draw");
        for (x, y) in [(20.0, y(2.0)), (100.0, 20.0), (100.0, HEADER_HEIGHT + 10.0), (100.0, HEIGHT - 40.0), (-1.0, -1.0)] {
            assert!(!p.hover(x, y), "drawers, header, titles and empty space select nothing");
        }
        assert_eq!(p.selected, 1, "leaving the row keeps it for Enter");
        p.key(Key::Down);
        assert_eq!(p.selected, 2, "the arrows go on from there");
        p.press(100.0, y(0.0));
        assert!(!p.hover(100.0, y(1.0)), "not while a button is held");
        p.release(100.0, y(1.0));
        p.open_months();
        assert!(!p.hover(100.0, y(1.0)), "the list is behind the picker");
    }

    #[test]
    fn the_mouse_never_scrolls_the_list() {
        let texts: Vec<String> = (0..60).map(|i| format!("texto {i}")).collect();
        let texts: Vec<(&str, Drawer)> = texts.iter().map(|t| (t.as_str(), Drawer::Texts)).collect();
        let (_dir, mut p) = panel(&texts);
        p.wheel(130.0, false);
        let (scroll, before) = (p.scroll, p.selected);
        for y in [HEADER_HEIGHT + 1.0, HEIGHT - 1.0] {
            assert!(p.hover(100.0, y), "a row cut by the edge");
            assert_eq!(p.scroll, scroll);
        }
        assert_ne!(p.selected, before);
        // The list moves under a mouse that stays still.
        let selected = p.selected;
        p.wheel(200.0, false);
        assert!(p.hover(100.0, HEIGHT - 1.0) && p.selected > selected);
    }

    #[test]
    fn holding_the_header_moves_the_window() {
        let (_dir, mut p) = panel(FEW);
        assert!(p.press(120.0, 20.0).is_empty());
        assert!(p.moving_window());
        assert!(p.release(120.0, 20.0).is_empty());
        assert!(!p.moving_window());
        p.press(WIDTH - 20.0, 20.0);
        assert!(p.search_open && !p.moving_window(), "the magnifier is still a button");
        p.press(100.0, HEADER_HEIGHT + 40.0);
        assert!(!p.moving_window(), "rows are not a handle");
    }

    #[test]
    fn a_title_opens_the_picker_and_a_month_jumps() {
        let (_dir, mut p) = panel(FEW);
        p.press(80.0, HEADER_HEIGHT + 10.0);
        p.release(80.0, HEADER_HEIGHT + 10.0);
        let months = p.months.as_ref().expect("open");
        let cell = months.cells.iter().find(|c| c.group.is_some()).unwrap();
        let (x, y) = (RAIL_WIDTH + cell.left + 3.0, HEADER_HEIGHT + cell.top + 3.0);
        p.press(x, y);
        p.release(x, y);
        assert!(p.months.is_none());
        assert_eq!(p.selected, 0);
    }

    #[test]
    fn new_copies_keep_the_selection_on_its_item() {
        let (_dir, mut p) = panel(FEW);
        p.key(Key::Down);
        save(&p.store(), "nuevo", Drawer::Texts, now_ms());
        p.refresh();
        assert_eq!((preview(&mut p).as_str(), p.selected), ("git pull", 2));
    }

    #[test]
    fn moving_an_item_by_hand() {
        let (_dir, mut p) = panel(FEW);
        let MenuItem { id, drawer, .. } = p.menu_item().unwrap();
        assert_eq!(drawer, Drawer::Texts);
        p.move_to(id, Drawer::Code);
        assert_eq!((p.count(3), p.count(4)), (1, 1));
        assert_eq!(preview(&mut p), "café andino");
    }

    #[test]
    fn long_lists_scroll_and_let_pages_go() {
        let texts: Vec<String> = (0..400).map(|i| format!("texto {i}")).collect();
        let texts: Vec<(&str, Drawer)> = texts.iter().map(|t| (t.as_str(), Drawer::Texts)).collect();
        let (_dir, mut p) = panel(&texts);
        assert_eq!(p.marker_top(), Some(TRACK_INSET));
        assert!(!p.wheel(f64::MAX, false));
        p.fetch_visible();
        assert_eq!(p.scroll, p.max_scroll());
        assert_eq!(p.visible_range().unwrap().1, 400);
        assert!(p.item(399).is_some() && p.item(200).is_none(), "only what is on screen is loaded");
        assert_eq!(preview(&mut p), "texto 399", "the selection is still the latest copy");
        // A smooth movement ends exactly on its target.
        assert!(p.wheel(-100.0, true));
        while p.scroll_step() {}
        assert_eq!(p.scroll, p.max_scroll() - 100.0);
        // Dragging the marker to the top.
        p.press(WIDTH - 5.0, 300.0);
        assert!(p.drag(0.0));
        assert_eq!(p.scroll, 0.0);
    }

    #[test]
    fn copied_only_closes_the_window_afterwards() {
        let (_dir, mut p) = panel(FEW);
        assert_eq!(p.copied_only(), [Action::ToastTimer(COPIED_MS)]);
        assert_eq!(p.toast_expired(), [Action::Hide]);
        p.key(Key::Delete);
        assert!(p.toast_expired().is_empty(), "deleting keeps the window open");
    }

    #[test]
    fn empty_history() {
        let (_dir, mut p) = panel(&[]);
        assert_eq!(p.empty_text, text().history_empty);
        for key in [Key::Down, Key::PageDown, Key::PageUp, Key::Enter, Key::Delete, Key::Favorite, Key::Tab { back: false }] {
            assert_eq!(p.key(key), Some(vec![]), "{key:?}");
        }
        p.press(100.0, 100.0);
        assert!(p.release(100.0, 100.0).is_empty());
    }
}
