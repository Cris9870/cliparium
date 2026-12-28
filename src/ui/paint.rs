//! Draws the main window. Colours from the theme.

use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use super::color;
use super::drawers::*;
use super::format::{self, LocalTime};
use super::geometry::{GRID_CELL_WIDTH, HEADER_HEIGHT as GROUP_HEIGHT};
use super::months::{CELL_HEIGHT, Months, TITLE_HEIGHT};
use super::panel::*;
use super::render::{Align, Font, Rect, Renderer, rect, rgba};
use super::theme::{Colors, Theme};
use crate::classify::Drawer;
use crate::lang;
use crate::store::{GroupKind, ItemView};

const W: f32 = WIDTH as f32;
const H: f32 = HEIGHT as f32;
const RAIL: f32 = RAIL_WIDTH as f32;
const HEADER: f32 = HEADER_HEIGHT as f32;
const PAD: f32 = SIDE as f32;
const LIST_W: f32 = LIST_WIDTH as f32;
const LIST_H: f32 = LIST_HEIGHT as f32;

/// Titles sit a little below the middle of their 32 px, closer to their items.
const GROUP_SHIFT: f32 = 4.0;

/// Where the text of the search box goes.
pub fn search_text_area(results: f32) -> Rect {
    let left = RAIL + PAD;
    rect(left, 0.0, W - PAD - 24.0 - 12.0 - results - 12.0 - left, HEADER - 2.0)
}

pub fn result_count(panel: &Panel) -> String {
    format::count(panel.geometry.total)
}

pub fn placeholder(panel: &Panel) -> String {
    (lang::text().search_in)(&name(panel.current).to_lowercase())
}

fn colors(panel: &Panel) -> &'static Colors {
    &panel.theme.drawers[panel.current]
}

/// `thumb` returns the picture of an image file once it is decoded.
pub fn paint(r: &Renderer, panel: &Panel, now: LocalTime, thumb: &dyn Fn(&str) -> Option<ID2D1Bitmap>) {
    let c = colors(panel);
    r.clear(Some(c.back));
    paint_rail(r, panel);
    paint_header(r, panel);
    let list = rect(RAIL, HEADER, LIST_W, LIST_H);
    r.clipped(list, || match &panel.months {
        Some(months) => paint_months(r, panel.theme, c, months),
        None => paint_list(r, panel, now, thumb),
    });
    if let Some(toast) = &panel.toast {
        let area = rect(RAIL + PAD, H - PAD - TOAST_HEIGHT as f32, LIST_W - 2.0 * PAD, TOAST_HEIGHT as f32);
        r.fill_rounded(area, 6.0, rgba(c.selected, 1.0));
        let front = rgba(c.on_selected, 1.0);
        let inner = rect(area.x + 14.0, area.y, area.w - 28.0, area.h);
        r.text(toast.text, Font::Item, inner, 1, Align::Left, front);
        if toast.undo.is_some() {
            let undo = lang::text().undo;
            r.text(undo, Font::ItemBold, inner, 1, Align::Right, front);
            let width = r.text_width(undo, Font::ItemBold);
            r.fill(rect(inner.x + inner.w - width, area.y + area.h / 2.0 + 8.0, width, 1.0), front);
        }
    }
}

fn paint_rail(r: &Renderer, panel: &Panel) {
    let theme = panel.theme;
    let height = H / DRAWERS.len() as f32;
    for (i, drawer) in DRAWERS.iter().enumerate() {
        let top = i as f32 * height;
        let c = &theme.drawers[i];
        let active = i == panel.current;
        let (back, icon, number) = match theme.active_tab {
            Some((back, front)) if active => (back, front, front),
            None if active => (c.back, c.icon, c.ink),
            _ => (c.tab, c.icon, c.number),
        };
        r.fill(rect(0.0, top, RAIL, height), rgba(back, 1.0));
        if !active && let Some(line) = theme.separator {
            r.fill(rect(RAIL - 2.0, top, 2.0, height), rgba(line, 1.0));
        }
        let (shade, strength) = theme.shade;
        if !active && strength > 0.0 {
            // CSS: inset -7px 0 8px -7px, a blur of 4 px of deviation.
            let shade = |alpha: f32| rgba(shade, strength * alpha);
            r.gradient(
                rect(RAIL - 10.0, top, 10.0, height),
                false,
                &[(0.0, shade(0.0)), (0.2, shade(0.023)), (0.4, shade(0.067)), (0.6, shade(0.159)), (0.8, shade(0.309)), (1.0, shade(0.5))],
            );
        }
        // Icon (21), gap (6) and number (12) centred together.
        let y = top + (height - 39.0) / 2.0;
        r.icon(drawer.icon, (RAIL - 21.0) / 2.0, y, 21.0, rgba(icon, 1.0));
        let font = if active { Font::SmallBold } else { Font::Small };
        r.text(&format::count(panel.count(i)), font, rect(0.0, y + 25.0, RAIL, 16.0), 1, Align::Center, rgba(number, 1.0));
    }
}

fn paint_header(r: &Renderer, panel: &Panel) {
    let ink = rgba(colors(panel).ink, 1.0);
    let right = W - PAD;
    let icon_x = right - 22.5;
    if panel.search_open {
        r.icon(CLOSE_ICON, icon_x + 0.5, (HEADER - 22.0) / 2.0, 20.0, ink);
        let area = rect(RAIL + PAD, 0.0, right - 36.0 - RAIL - PAD, HEADER - 2.0);
        r.text(&result_count(panel), Font::Range, area, 1, Align::Right, ink);
        r.fill(rect(RAIL, HEADER - 2.0, LIST_W, 2.0), ink);
        return;
    }
    r.icon(SEARCH_ICON, icon_x, (HEADER - 21.0) / 2.0, 21.0, ink);
    let mut end = right - 24.0 - 14.0;
    if let Some((first, last)) = panel.visible_range() {
        let range = (lang::text().range)(&format::count(first), &format::count(last));
        let width = r.text_width(&range, Font::Range);
        r.text(&range, Font::Range, rect(end - width, 0.0, width, HEADER), 1, Align::Right, ink);
        end -= width + 14.0;
    }
    let left = RAIL + PAD;
    let title = rgba(colors(panel).title, 1.0);
    r.text(name(panel.current), Font::Title, rect(left, 0.0, end - left, HEADER), 1, Align::Left, title);
}

fn paint_group_title(r: &Renderer, text: &str, y: f32, chevron: bool, ink: D2D1_COLOR_F) {
    let left = RAIL + PAD;
    let y = y + GROUP_SHIFT;
    r.text(text, Font::Group, rect(left, y, LIST_W - 2.0 * PAD, GROUP_HEIGHT as f32), 1, Align::Left, ink);
    if chevron {
        let x = left + r.text_width(text, Font::Group) + 5.0;
        r.icon(CHEVRON_ICON, x, y + (GROUP_HEIGHT as f32 - 14.0) / 2.0, 14.0, ink);
    }
}

fn paint_list(r: &Renderer, panel: &Panel, now: LocalTime, thumb: &dyn Fn(&str) -> Option<ID2D1Bitmap>) {
    let (theme, c) = (panel.theme, colors(panel));
    let ink = rgba(c.ink, 1.0);
    let g = &panel.geometry;
    let Some((first, last)) = g.visible(panel.scroll, panel.scroll + LIST_HEIGHT) else {
        let lines = 4;
        let height = lines as f32 * Font::Item.line_height();
        // `text` centres vertically, so give it just the height it needs to start at the top.
        let used = r.lines(panel.empty_text, Font::Item, LIST_W - 2.0 * PAD) as f32 * Font::Item.line_height();
        let area = rect(RAIL + PAD, HEADER + 24.0, LIST_W - 2.0 * PAD, used.min(height));
        r.text(panel.empty_text, Font::Item, area, lines, Align::Left, ink);
        return;
    };
    // From the list to the screen.
    let to_screen = |y: f64| HEADER + (y - panel.scroll) as f32;

    for block in &g.blocks {
        let y = to_screen(block.header_top);
        if block.group.kind != GroupKind::Favorites && y + GROUP_HEIGHT as f32 > HEADER && y < H {
            paint_group_title(r, &format::group_label(&block.group.kind), y, true, ink);
        }
    }
    for index in first..=last {
        let at = g.item(index);
        let area = rect(RAIL + at.left as f32, to_screen(at.top), LIST_W, at.height as f32);
        let selected = index == panel.selected;
        let item = panel.item(index);
        if g.grid {
            let cell = rect(area.x, area.y, GRID_CELL_WIDTH as f32, area.h);
            paint_picture(r, item, cell, c, thumb);
            if selected {
                r.stroke_rounded(cell.inset(-1.5), 7.5, 3.0, rgba(c.selected, 1.0));
            }
        } else {
            if selected {
                let (side, radius) = theme.row;
                let row = rect(area.x + side, area.y, area.w - 2.0 * side, area.h);
                r.fill_rounded(row, radius, rgba(c.selected, 1.0));
            }
            if let Some(item) = item {
                paint_row(r, panel, item, area, selected, now, thumb);
            }
        }
    }

    if let Some(marker) = panel.marker_top() {
        if panel.scroll < panel.max_scroll() - 1.0 {
            let shade = [(0.0, rgba(theme.shade.0, 0.0)), (1.0, rgba(theme.shade.0, 0.12))];
            r.gradient(rect(RAIL, H - 12.0, LIST_W, 12.0), true, &shade);
        }
        let inset = TRACK_INSET as f32;
        let track = rect(W - 8.0, HEADER + inset, 4.0, LIST_H - 2.0 * inset);
        r.fill_rounded(track, 2.0, rgba(c.ink, theme.track));
        r.fill_rounded(rect(track.x, HEADER + marker as f32, 4.0, MARKER_HEIGHT as f32), 2.0, ink);
    }
}

fn paint_picture(
    r: &Renderer,
    item: Option<&ItemView>,
    area: Rect,
    c: &Colors,
    thumb: &dyn Fn(&str) -> Option<ID2D1Bitmap>,
) {
    match item.and_then(|i| i.image.as_deref()).and_then(thumb) {
        Some(picture) => r.picture(&picture, area, 6.0),
        // Still being decoded (or its file is damaged).
        None => r.fill_rounded(area, 6.0, rgba(c.ink, 0.06)),
    }
}

fn paint_row(
    r: &Renderer,
    panel: &Panel,
    item: &ItemView,
    row: Rect,
    selected: bool,
    now: LocalTime,
    thumb: &dyn Fn(&str) -> Option<ID2D1Bitmap>,
) {
    const GAP: f32 = 12.0;
    let c = colors(panel);
    let color = rgba(if selected { c.on_selected } else { c.ink }, 1.0);
    let mut left = row.x + PAD;
    let right = row.x + row.w - PAD;

    let mut end = right;
    // Favourites follow their own order: dates there would only take room.
    if panel.current != FAVORITES {
        let when = format::when(LocalTime::from_ms(item.last_copied), now);
        let when_width = r.text_width(&when, Font::Small);
        r.text(&when, Font::Small, rect(right - when_width, row.y, when_width, row.h), 1, Align::Right, color);
        end -= when_width + GAP;
        if item.favorite {
            const STAR: f32 = 14.0;
            end -= STAR - 6.0;
            r.icon(STAR_ICON, end, row.y + (row.h - STAR) / 2.0, STAR, color);
            end -= GAP - 4.0;
        }
    }

    if item.image.is_some() {
        paint_picture(r, Some(item), rect(left, row.y + (row.h - 68.0) / 2.0, 102.0, 68.0), c, thumb);
        left += 102.0 + 10.0;
        let mut label = item.image_label.unwrap_or_default().to_string();
        if let (Some(w), Some(h)) = (item.width, item.height) {
            // Non-breaking spaces: the size stays together if it needs a second line.
            label += &format!(" {w}\u{a0}×\u{a0}{h}");
        }
        r.text(&label, Font::Item, rect(left, row.y, end - left, row.h), 2, Align::Left, color);
        return;
    }
    if item.color {
        let (x, y) = (left + 8.0, row.y + row.h / 2.0);
        if let Some([red, green, blue, alpha]) = color::parse(&item.preview) {
            let swatch = D2D1_COLOR_F { r: red, g: green, b: blue, a: alpha };
            r.fill_circle(x, y, 8.0, swatch);
        }
        // The ring keeps colours close to the background visible.
        r.stroke_circle(x, y, 8.0, 1.5, rgba(panel.theme.ring.0, panel.theme.ring.1));
        left += 16.0 + 10.0;
    }
    let mono = item.drawer == Drawer::Code.id() || item.drawer == Drawer::Commands.id();
    let texts = DRAWERS[panel.current].id == Some(Drawer::Texts);
    r.text(
        &one_line(&item.preview),
        if mono { Font::Mono } else { Font::Item },
        rect(left, row.y, end - left, row.h),
        // Textos always shows two lines; elsewhere only the selected row does.
        if texts || selected { 2 } else { 1 },
        Align::Left,
        color,
    );
}

/// Line breaks, tabs and repeated spaces take the room of one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn paint_months(r: &Renderer, theme: &Theme, c: &Colors, months: &Months) {
    let to_screen = |y: f64| HEADER + (y - months.scroll) as f32;
    for (title, top) in &months.titles {
        let y = to_screen(*top);
        if y + TITLE_HEIGHT as f32 > HEADER && y < H {
            paint_group_title(r, title, y - GROUP_SHIFT / 2.0, false, rgba(c.ink, 1.0));
        }
    }
    for cell in &months.cells {
        let area = rect(RAIL + cell.left as f32, to_screen(cell.top), cell.width as f32, CELL_HEIGHT as f32);
        if area.y + area.h < HEADER || area.y > H {
            continue;
        }
        let current = cell.group == Some(months.current);
        let color = match cell.group {
            None => rgba(c.ink, 0.45),
            Some(_) if current => rgba(c.on_selected, 1.0),
            Some(_) => rgba(c.ink, 1.0),
        };
        if cell.group.is_some() {
            r.fill_rounded(area, 5.0, if current { rgba(c.selected, 1.0) } else { rgba(theme.cell.0, theme.cell.1) });
        }
        let inner = rect(area.x + 9.0, area.y, area.w - 18.0, area.h);
        r.text(&cell.label, if current { Font::ItemBold } else { Font::MonthName }, inner, 1, Align::Left, color);
        r.text(&format::count(cell.count), Font::Small, inner, 1, Align::Right, color);
    }
}

/// A choice of theme in Ajustes: a small window with its colours (`night` on the right
/// half, the same theme except in the automatic choice) and its name.
pub fn paint_theme_choice(r: &Renderer, area: Rect, name: &str, (day, night): (&Theme, &Theme), chosen: bool) {
    let ink = rgba(INK, 1.0);
    if chosen {
        r.fill_rounded(area, 6.0, rgba(INK, 0.08));
        r.stroke_rounded(area.inset(1.0), 5.0, 2.0, ink);
    }
    let sample = rect(area.x + 6.0, area.y + 6.0, 64.0, area.h - 12.0);
    let half = rect(sample.x + sample.w / 2.0, sample.y, sample.w / 2.0, sample.h);
    r.clipped(sample, || paint_sample(r, day, sample));
    r.clipped(half, || paint_sample(r, night, sample));
    r.stroke_rounded(sample.inset(-0.5), 1.0, 1.0, rgba(INK, 0.25));
    let left = sample.x + sample.w + 12.0;
    let font = if chosen { Font::ItemBold } else { Font::Item };
    r.text(name, font, rect(left, area.y, area.x + area.w - left - 4.0, area.h), 1, Align::Left, ink);
}

fn paint_sample(r: &Renderer, theme: &Theme, area: Rect) {
    const RAIL: f32 = 13.0;
    let c = &theme.drawers[0];
    r.fill(area, rgba(c.back, 1.0));
    let height = area.h / theme.drawers.len() as f32;
    for (i, d) in theme.drawers.iter().enumerate() {
        let tab = rect(area.x, area.y + i as f32 * height, RAIL, height + 0.5);
        r.fill(tab, rgba(d.tab, 1.0));
        // Themes with plain tabs keep the colour in the icons.
        if d.icon != d.ink {
            r.fill_circle(tab.x + RAIL / 2.0, tab.y + height / 2.0, 1.8, rgba(d.icon, 1.0));
        }
    }
    let line = |y: f32, w: f32, color: D2D1_COLOR_F| r.fill(rect(area.x + RAIL + 5.0, area.y + y, w, 2.5), color);
    line(6.0, 16.0, rgba(c.title, 1.0));
    let row = rect(area.x + RAIL, area.y + 13.0, area.w - RAIL, 9.0);
    let side = theme.row.0 / 4.0;
    r.fill_rounded(rect(row.x + side, row.y, row.w - 2.0 * side, row.h), theme.row.1 / 3.0, rgba(c.selected, 1.0));
    line(16.3, 32.0, rgba(c.on_selected, 0.8));
    line(27.0, 36.0, rgba(c.ink, 0.6));
    line(33.5, 26.0, rgba(c.ink, 0.6));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Group, Layout};
    use crate::ui::geometry::Geometry;

    /// The texts of the main window fit in their place, in every language.
    #[test]
    fn texts_fit() {
        let r = Renderer::new(false).unwrap();
        let inner = LIST_W - 2.0 * PAD;
        for t in lang::ALL {
            lang::with(t.code, || {
                for text in [t.deleted, t.favorite_added, t.favorite_removed] {
                    let width = r.text_width(text, Font::Item) + r.text_width(t.undo, Font::ItemBold);
                    assert!(width + 28.0 + 12.0 <= inner, "{text}");
                }
                for text in [t.copied_only, t.copy_failed] {
                    assert!(r.text_width(text, Font::Item) + 28.0 <= inner, "{text}");
                }
                let range = r.text_width(&(t.range)("99,990", "99,999"), Font::Range);
                for (name, _) in t.drawers {
                    let width = r.text_width(name, Font::Title) + range;
                    assert!(width + 24.0 + 14.0 + 14.0 <= inner, "{name}");
                }
                let kinds = [GroupKind::Today, GroupKind::Yesterday];
                let kinds = kinds.into_iter().chain((1..=12).map(|month| GroupKind::Month { year: 2026, month }));
                let groups = kinds.map(|kind| Group { kind, count: 9_999 }).collect();
                let layout = Layout { total: 14 * 9_999, groups, tall: vec![] };
                let months = Months::new(&Geometry::new(layout, false, 40.0).blocks, 0, (2026, 12));
                assert_eq!(months.cells.len(), 14);
                for cell in &months.cells {
                    let width = r.text_width(&cell.label, Font::ItemBold)
                        + r.text_width(&format::count(cell.count), Font::Small);
                    assert!(width + 18.0 + 4.0 <= cell.width as f32, "{}", cell.label);
                }
            });
        }
    }
}
