//! Positions of every row of the virtual list, computed from group sizes alone,
//! so the interface never needs to load the whole history. In logical pixels.

use crate::store::{Group, GroupKind, Layout};

pub const HEADER_HEIGHT: f64 = 32.0;
pub const ROW_HEIGHT: f64 = 40.0;
pub const TEXT_ROW_HEIGHT: f64 = 50.0;
pub const TALL_ROW_HEIGHT: f64 = 80.0;
pub const GRID_CELL_WIDTH: f64 = 136.0;
pub const GRID_CELL_HEIGHT: f64 = 92.0;
pub const GRID_GAP: f64 = 8.0;
const GRID_COLUMNS: u64 = 2;
pub const SIDE_PADDING: f64 = 16.0;
const BOTTOM_PADDING: f64 = 8.0;

#[derive(Debug)]
pub struct Block {
    pub group: Group,
    pub header_top: f64,
    items_top: f64,
    /// Index of the block's first item in the whole list.
    pub start: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ItemBox {
    pub top: f64,
    pub left: f64,
    pub height: f64,
}

#[derive(Debug, Default)]
pub struct Geometry {
    pub blocks: Vec<Block>,
    pub total: u64,
    pub height: f64,
    pub grid: bool,
    row_height: f64,
    /// Sorted indices of tall rows (images in «Todo» and «Favoritos»).
    tall: Vec<u64>,
}

impl Geometry {
    pub fn new(layout: Layout, grid: bool, row_height: f64) -> Geometry {
        let mut g = Geometry {
            blocks: Vec::with_capacity(layout.groups.len()),
            total: layout.total,
            height: 0.0,
            grid,
            row_height,
            tall: layout.tall,
        };
        let (mut y, mut start) = (0.0, 0);
        for group in layout.groups {
            let count = group.count;
            let titled = group.kind != GroupKind::Favorites;
            let items_top = y + if titled { HEADER_HEIGHT } else { 0.0 };
            g.blocks.push(Block { group, header_top: y, items_top, start });
            y = items_top + g.items_height(start, count);
            start += count;
        }
        g.height = if g.total == 0 { 0.0 } else { y + BOTTOM_PADDING };
        g
    }

    fn items_height(&self, start: u64, count: u64) -> f64 {
        if self.grid {
            return count.div_ceil(GRID_COLUMNS) as f64 * (GRID_CELL_HEIGHT + GRID_GAP);
        }
        count as f64 * self.row_height + self.extra(start, start + count)
    }

    /// Height added by the tall rows with index in `[from, to)`.
    fn extra(&self, from: u64, to: u64) -> f64 {
        let below = |n| self.tall.partition_point(|&t| t < n);
        (below(to) - below(from)) as f64 * (TALL_ROW_HEIGHT - self.row_height)
    }

    pub fn is_tall(&self, index: u64) -> bool {
        self.tall.binary_search(&index).is_ok()
    }

    /// Position in `blocks` of the group that holds item `index`. The list must not be empty.
    pub fn block_index(&self, index: u64) -> usize {
        self.blocks.partition_point(|b| b.start <= index).saturating_sub(1)
    }

    pub fn item(&self, index: u64) -> ItemBox {
        let block = &self.blocks[self.block_index(index)];
        let local = index - block.start;
        if self.grid {
            return ItemBox {
                top: block.items_top + (local / GRID_COLUMNS) as f64 * (GRID_CELL_HEIGHT + GRID_GAP),
                left: SIDE_PADDING + (local % GRID_COLUMNS) as f64 * (GRID_CELL_WIDTH + GRID_GAP),
                height: GRID_CELL_HEIGHT,
            };
        }
        ItemBox {
            top: block.items_top + local as f64 * self.row_height + self.extra(block.start, index),
            left: 0.0,
            height: if self.is_tall(index) { TALL_ROW_HEIGHT } else { self.row_height },
        }
    }

    /// First and last items that overlap `[top, bottom)`.
    pub fn visible(&self, top: f64, bottom: f64) -> Option<(u64, u64)> {
        if self.total == 0 {
            return None;
        }
        let (mut lo, mut hi) = (0, self.total - 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let b = self.item(mid);
            if b.top + b.height > top { hi = mid } else { lo = mid + 1 }
        }
        let first = lo;
        hi = self.total - 1;
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.item(mid).top < bottom { lo = mid } else { hi = mid - 1 }
        }
        let found = self.item(first);
        (found.top < bottom && found.top + found.height > top).then_some((first, lo))
    }

    /// Item at a point of the list (`y` measured from the top of the list).
    pub fn item_at(&self, x: f64, y: f64) -> Option<u64> {
        let (first, last) = self.visible(y, y + 1.0)?;
        (first..=last).find(|&i| {
            let b = self.item(i);
            let inside_x = !self.grid || (x >= b.left && x < b.left + GRID_CELL_WIDTH);
            inside_x && y >= b.top && y < b.top + b.height
        })
    }

    /// Group whose title is at height `y` of the list.
    pub fn header_at(&self, y: f64) -> Option<usize> {
        self.blocks.iter().position(|b| y >= b.header_top && y < b.items_top)
    }

    /// Grid only: the item one row up or down, keeping the column when it exists.
    pub fn grid_step(&self, index: u64, down: bool) -> u64 {
        let at = self.block_index(index);
        let block = &self.blocks[at];
        let local = index - block.start;
        let (row, col) = (local / GRID_COLUMNS, local % GRID_COLUMNS);
        let rows = |b: &Block| b.group.count.div_ceil(GRID_COLUMNS);
        let (target, target_row) = if down {
            if row + 1 < rows(block) {
                (block, row + 1)
            } else if let Some(next) = self.blocks.get(at + 1) {
                (next, 0)
            } else {
                return index;
            }
        } else if row > 0 {
            (block, row - 1)
        } else if at > 0 {
            let previous = &self.blocks[at - 1];
            (previous, rows(previous) - 1)
        } else {
            return index;
        };
        target.start + (target_row * GRID_COLUMNS + col).min(target.group.count - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(counts: &[u64], tall: &[u64]) -> Layout {
        Layout {
            total: counts.iter().sum(),
            groups: counts.iter().map(|&count| Group { kind: GroupKind::Today, count }).collect(),
            tall: tall.to_vec(),
        }
    }

    #[test]
    fn rows_follow_titles_and_tall_rows() {
        let g = Geometry::new(layout(&[3, 2], &[1]), false, ROW_HEIGHT);
        assert_eq!(g.item(0).top, 32.0);
        assert_eq!((g.item(1).top, g.item(1).height), (72.0, 80.0));
        assert_eq!(g.item(2).top, 152.0);
        assert_eq!(g.blocks[1].header_top, 192.0);
        assert_eq!(g.item(3).top, 224.0);
        assert_eq!(g.height, 304.0 + 8.0);
    }

    #[test]
    fn visible_matches_a_full_scan() {
        let g = Geometry::new(layout(&[5, 40, 7], &[0, 3, 20, 21, 44]), false, ROW_HEIGHT);
        for top in (0..g.height as i32).step_by(13) {
            let (top, bottom) = (top as f64, top as f64 + 200.0);
            let all: Vec<u64> = (0..g.total)
                .filter(|&i| g.item(i).top + g.item(i).height > top && g.item(i).top < bottom)
                .collect();
            let expected = all.first().map(|&f| (f, *all.last().unwrap()));
            assert_eq!(g.visible(top, bottom), expected, "at {top}");
        }
    }

    #[test]
    fn favorites_have_no_title() {
        let mut l = layout(&[2], &[]);
        l.groups[0].kind = GroupKind::Favorites;
        let g = Geometry::new(l, false, ROW_HEIGHT);
        assert_eq!((g.item(0).top, g.header_at(5.0), g.item_at(5.0, 5.0)), (0.0, None, Some(0)));
    }

    #[test]
    fn empty_list() {
        let g = Geometry::new(layout(&[], &[]), false, ROW_HEIGHT);
        assert_eq!((g.height, g.visible(0.0, 400.0), g.item_at(5.0, 5.0)), (0.0, None, None));
    }

    #[test]
    fn grid_steps_keep_the_column_and_cross_groups() {
        let g = Geometry::new(layout(&[3, 4], &[]), true, ROW_HEIGHT);
        assert_eq!(g.grid_step(1, true), 2, "last row has one cell");
        assert_eq!(g.grid_step(2, true), 3, "next group, same column");
        assert_eq!(g.grid_step(4, false), 2, "previous group, shorter row");
        assert_eq!(g.grid_step(0, false), 0);
        assert_eq!(g.grid_step(6, true), 6);
    }

    #[test]
    fn hits_in_the_grid_skip_the_gaps() {
        let g = Geometry::new(layout(&[4], &[]), true, ROW_HEIGHT);
        assert_eq!(g.item_at(20.0, 40.0), Some(0));
        assert_eq!(g.item_at(170.0, 40.0), Some(1));
        assert_eq!(g.item_at(155.0, 40.0), None, "between columns");
        assert_eq!(g.item_at(20.0, 127.0), None, "between rows");
        assert_eq!(g.item_at(20.0, 135.0), Some(2));
        assert_eq!(g.header_at(10.0), Some(0));
    }
}
