//! Month picker: opens from any group title and covers only the list. Built from
//! the groups on screen, so its counts already follow the open drawer and the search.

use super::format;
use super::geometry::Block;
use crate::lang::text;
use crate::store::GroupKind;

pub const TITLE_HEIGHT: f64 = 32.0;
pub const CELL_HEIGHT: f64 = 42.0;
/// Width of a month. «Hoy» and «Ayer» share the row between two, for longer languages.
const CELL_WIDTH: f64 = 90.0;
const GAP: f64 = 5.0;
const SIDE: f64 = 16.0;
const BOTTOM_PADDING: f64 = 12.0;

#[derive(Debug)]
pub struct Cell {
    pub label: String,
    /// Group of the list, or `None` if that month has nothing.
    pub group: Option<usize>,
    pub count: u64,
    pub left: f64,
    pub top: f64,
    pub width: f64,
}

#[derive(Debug)]
pub struct Months {
    /// Text and top of «Reciente» and each year.
    pub titles: Vec<(String, f64)>,
    pub cells: Vec<Cell>,
    pub height: f64,
    /// Group highlighted: the one at the top of the list.
    pub current: usize,
    pub scroll: f64,
}

impl Months {
    /// Months go from this one (`now` is year and month) back to the oldest with items.
    pub fn new(blocks: &[Block], current: usize, now: (i32, u32)) -> Months {
        let mut picker =
            Months { titles: Vec::new(), cells: Vec::new(), height: 0.0, current, scroll: 0.0 };
        let find = |kind: GroupKind| blocks.iter().position(|b| b.group.kind == kind);
        let count = |group: Option<usize>| group.map_or(0, |g| blocks[g].group.count);

        let recent = [(text().today, find(GroupKind::Today)), (text().yesterday, find(GroupKind::Yesterday))];
        picker.section(text().recent.into(), 2, recent.map(|(label, g)| (label.to_string(), g, count(g))).into());

        let months: Vec<(i32, u32)> = blocks
            .iter()
            .filter_map(|b| match b.group.kind {
                GroupKind::Month { year, month } => Some((year, month)),
                _ => None,
            })
            .collect();
        if let Some(&oldest) = months.iter().min() {
            let newest = months.iter().copied().max().unwrap_or(now).max(now);
            for year in (oldest.0..=newest.0).rev() {
                let cells = (1..=12u32)
                    .rev()
                    .filter(|&month| (year, month) >= oldest && (year, month) <= newest)
                    .map(|month| {
                        let group = find(GroupKind::Month { year, month });
                        (format::month_cell(month), group, count(group))
                    })
                    .collect();
                picker.section(year.to_string(), 3, cells);
            }
        }
        picker.height += BOTTOM_PADDING;
        picker
    }

    fn section(&mut self, title: String, columns: usize, cells: Vec<(String, Option<usize>, u64)>) {
        self.titles.push((title, self.height));
        let top = self.height + TITLE_HEIGHT;
        let rows = cells.len().div_ceil(columns) as f64;
        let width = (3.0 * (CELL_WIDTH + GAP)) / columns as f64 - GAP;
        for (i, (label, group, count)) in cells.into_iter().enumerate() {
            self.cells.push(Cell {
                label,
                group,
                count,
                left: SIDE + (i % columns) as f64 * (width + GAP),
                width,
                top: top + (i / columns) as f64 * (CELL_HEIGHT + GAP),
            });
        }
        self.height = top + rows * (CELL_HEIGHT + GAP) - GAP;
    }

    /// Scrolls so the highlighted month is on screen.
    pub fn show_current(&mut self, view: f64) {
        if let Some(cell) = self.cells.iter().find(|c| c.group == Some(self.current)) {
            self.scroll = (cell.top + CELL_HEIGHT + BOTTOM_PADDING - view).max(0.0);
        }
    }

    pub fn scroll_by(&mut self, delta: f64, view: f64) {
        self.scroll = (self.scroll + delta).clamp(0.0, (self.height - view).max(0.0));
    }

    /// Group of the cell at a point (`y` from the top of the screen area of the list).
    pub fn group_at(&self, x: f64, y: f64) -> Option<usize> {
        let y = y + self.scroll;
        self.cells
            .iter()
            .find(|c| x >= c.left && x < c.left + c.width && y >= c.top && y < c.top + CELL_HEIGHT)?
            .group
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Group, Layout};
    use crate::ui::geometry::Geometry;

    fn picker() -> Months {
        let month = |year, month, count| Group { kind: GroupKind::Month { year, month }, count };
        let groups =
            vec![Group { kind: GroupKind::Yesterday, count: 1 }, month(2026, 12, 4), month(2026, 2, 9), month(2025, 11, 5)];
        let layout = Layout { total: 19, groups, tall: vec![] };
        Months::new(&Geometry::new(layout, false, 40.0).blocks, 0, (2026, 12))
    }

    #[test]
    fn newest_month_first_down_to_the_oldest() {
        let p = picker();
        let titles: Vec<&str> = p.titles.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(titles, ["Reciente", "2026", "2025"]);
        assert_eq!(p.cells[2].label, "Dic");
        assert_eq!(p.cells[2].count, 4);
        assert_eq!(p.cells.last().unwrap().label, "Nov");
        assert_eq!(p.cells.len(), 2 + 12 + 2);
        assert_eq!((p.cells[0].group, p.cells[0].count), (None, 0), "nothing today");
    }

    #[test]
    fn only_months_with_items_can_be_picked() {
        let p = picker();
        let at = |c: &Cell| p.group_at(c.left + 5.0, c.top + 5.0);
        assert_eq!(at(&p.cells[0]), None);
        assert_eq!(at(&p.cells[1]), Some(0));
        assert_eq!(at(&p.cells[2]), Some(1));
        assert_eq!(p.group_at(p.cells[1].left - 2.0, 40.0), None, "gap");
    }

    #[test]
    fn scroll_stays_inside() {
        let mut p = picker();
        p.scroll_by(9999.0, 200.0);
        assert_eq!(p.scroll, p.height - 200.0);
        p.scroll_by(-9999.0, 200.0);
        assert_eq!(p.scroll, 0.0);
        p.scroll_by(50.0, 5000.0);
        assert_eq!(p.scroll, 0.0, "everything fits");
    }
}
