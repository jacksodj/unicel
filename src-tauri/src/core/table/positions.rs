//! Ordered indexes over grid positions, so that the cells inside a
//! rectangle can be found without visiting the rectangle.
//!
//! Two questions come up when ranges are large (`A1:ZZZ9999` has about 180
//! million addresses):
//! - *Which members lie inside this rectangle?* [`PositionIndex`] keeps
//!   members ordered column by column and answers at a cost of one step per
//!   member returned plus one ordered seek per column of the rectangle that
//!   holds members outside it.
//! - *Which rectangles contain this position?* [`RectangleIndex`] answers
//!   with the rectangles registered over that position, without testing
//!   every rectangle when they are numerous and narrow.
//!
//! Why column by column: sheets are mostly tall columns of data with
//! formulas in neighbouring columns of the same rows, and most ranges are
//! a column or a few. In row-major order, `SUM(A1:A1000)` next to a column
//! of formulas has to skip the other column in every row (a seek per row;
//! measured, this made recalculating 2,000 such formulas after one edit
//! take 1.4 s in a debug build, all of it in those seeks). In column-major
//! order the same scan is one contiguous walk.

use crate::core::address::{CellAddr, CellRange};
use std::collections::btree_map;
use std::collections::{BTreeMap, HashMap};

/// A 1-based `(row, column number)` pair.
pub(crate) type Position = (usize, usize);

/// Values keyed by grid position.
#[derive(Debug, Clone)]
pub(crate) struct PositionIndex<V> {
    /// Keyed by `(column, row)`: column-major order.
    map: BTreeMap<(usize, usize), V>,
}

impl<V> Default for PositionIndex<V> {
    fn default() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }
}

impl<V> PositionIndex<V> {
    pub(crate) fn insert(&mut self, (row, col): Position, value: V) -> Option<V> {
        self.map.insert((col, row), value)
    }

    pub(crate) fn remove(&mut self, &(row, col): &Position) -> Option<V> {
        self.map.remove(&(col, row))
    }

    pub(crate) fn clear(&mut self) {
        self.map.clear();
    }

    /// The members inside `range`, column by column, top to bottom (sort
    /// by `(row, column)` for row-major order).
    pub(crate) fn in_rect(&self, range: &CellRange) -> InRect<'_, V> {
        let bounds = Bounds {
            first_row: range.first_row(),
            last_row: range.last_row(),
            last_col: range.last_col(),
        };
        InRect {
            map: &self.map,
            members: Some(bounds.from(&self.map, range.first_col(), range.first_row())),
            bounds,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Bounds {
    first_row: usize,
    last_row: usize,
    last_col: usize,
}

impl Bounds {
    /// The members from `(col, row)` to the rectangle's last position.
    fn from<'a, V>(
        &self,
        map: &'a BTreeMap<(usize, usize), V>,
        col: usize,
        row: usize,
    ) -> btree_map::Range<'a, (usize, usize), V> {
        map.range((col, row)..=(self.last_col, self.last_row))
    }
}

/// Iterator over the members of a [`PositionIndex`] inside a rectangle.
///
/// It walks the members between the rectangle's first and last positions
/// in column-major order. A member above or below the row band costs one
/// seek to the band in its column or the next column, so the cost is one
/// step per member returned plus at most one seek per column that also
/// holds members outside the band. Empty space costs nothing.
pub(crate) struct InRect<'a, V> {
    map: &'a BTreeMap<(usize, usize), V>,
    bounds: Bounds,
    /// The members from the current point to the rectangle's last
    /// position; `None` once finished.
    members: Option<btree_map::Range<'a, (usize, usize), V>>,
}

impl<'a, V> Iterator for InRect<'a, V> {
    type Item = (Position, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        let bounds = self.bounds;
        loop {
            let (&(col, row), value) = self.members.as_mut()?.next()?;
            let resume = if row < bounds.first_row {
                Some(col)
            } else if row > bounds.last_row {
                col.checked_add(1).filter(|next| *next <= bounds.last_col)
            } else {
                return Some(((row, col), value));
            };
            self.members = resume.map(|col| bounds.from(self.map, col, bounds.first_row));
        }
    }
}

/// Rows per tile of a [`RectangleIndex`].
const ROW_BLOCK: usize = 64;

/// A rectangle covering more tiles than this is kept in a list that every
/// query scans, instead of being copied into each tile.
const MAX_TILES: usize = 64;

/// Rectangles, each registered by an owner cell, that can be asked which
/// of them contain a position.
///
/// A rectangle covering at most [`MAX_TILES`] tiles (one column by
/// [`ROW_BLOCK`] rows each) is filed under every tile it touches, so a query
/// looks at the rectangles near the position only. Larger rectangles (wide
/// ones, or columns longer than `MAX_TILES * ROW_BLOCK` rows) go in a list
/// that every query scans. Measured with 2,000 formulas over the same
/// 1,000-row column, finding what to recalculate after one edit took 12 ms
/// with the tiles and 103 ms scanning every rectangle (debug build).
#[derive(Debug, Clone)]
pub(crate) struct RectangleIndex<O = CellAddr> {
    tiles: HashMap<(usize, usize), Vec<(O, CellRange)>>,
    large: Vec<(O, CellRange)>,
}

impl<O> Default for RectangleIndex<O> {
    fn default() -> Self {
        Self {
            tiles: HashMap::new(),
            large: Vec::new(),
        }
    }
}

impl<O: Clone + PartialEq> RectangleIndex<O> {
    /// The tiles a rectangle is filed under, or `None` when it is large.
    fn tiles_of(range: &CellRange) -> Option<impl Iterator<Item = (usize, usize)>> {
        let first_block = range.first_row() / ROW_BLOCK;
        let last_block = range.last_row() / ROW_BLOCK;
        let blocks = last_block - first_block + 1;
        let count = range.width().checked_mul(blocks)?;
        if count > MAX_TILES {
            return None;
        }
        let (first_col, last_col) = (range.first_col(), range.last_col());
        Some(
            (first_col..=last_col)
                .flat_map(move |col| (first_block..=last_block).map(move |block| (col, block))),
        )
    }

    pub(crate) fn insert(&mut self, owner: &O, range: CellRange) {
        match Self::tiles_of(&range) {
            Some(tiles) => {
                for tile in tiles {
                    self.tiles
                        .entry(tile)
                        .or_default()
                        .push((owner.clone(), range));
                }
            }
            None => self.large.push((owner.clone(), range)),
        }
    }

    pub(crate) fn remove(&mut self, owner: &O, range: &CellRange) {
        let keep = |entry: &(O, CellRange)| !(entry.0 == *owner && entry.1 == *range);
        match Self::tiles_of(range) {
            Some(tiles) => {
                for tile in tiles {
                    if let Some(entries) = self.tiles.get_mut(&tile) {
                        entries.retain(keep);
                        if entries.is_empty() {
                            self.tiles.remove(&tile);
                        }
                    }
                }
            }
            None => self.large.retain(keep),
        }
    }

    /// Owners of the rectangles that contain `position`. An owner with
    /// several such rectangles is listed once per rectangle.
    pub(crate) fn owners_containing(&self, position: Position) -> impl Iterator<Item = &O> + '_ {
        let (row, col) = position;
        let near = self
            .tiles
            .get(&(col, row / ROW_BLOCK))
            .map(Vec::as_slice)
            .unwrap_or_default();
        near.iter()
            .chain(self.large.iter())
            .filter(move |(_, range)| range.contains_position(row, col))
            .map(|(owner, _)| owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(a: &str, b: &str) -> CellRange {
        CellRange::new(&CellAddr::parse(a).unwrap(), &CellAddr::parse(b).unwrap()).unwrap()
    }

    #[test]
    fn in_rect_returns_members_inside_in_column_major_order() {
        let mut index = PositionIndex::default();
        for (row, col) in [(1, 1), (1, 5), (2, 2), (3, 3), (3, 1), (9, 2), (500, 2)] {
            index.insert((row, col), ());
        }
        let found: Vec<Position> = index.in_rect(&range("B1", "C9")).map(|(p, _)| p).collect();
        assert_eq!(found, [(2, 2), (9, 2), (3, 3)]);
        let all: Vec<Position> = index
            .in_rect(&range("A1", "ZZZ9999"))
            .map(|(p, _)| p)
            .collect();
        assert_eq!(all.len(), 7);
        assert!(all.windows(2).all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)));
        assert_eq!(index.in_rect(&range("D2", "D400")).count(), 0);
    }

    #[test]
    fn rectangle_index_finds_small_and_large_rectangles() {
        let mut index = RectangleIndex::default();
        let (f1, f2, f3) = (
            CellAddr::new("Z", 1),
            CellAddr::new("Z", 2),
            CellAddr::new("Z", 3),
        );
        index.insert(&f1, range("A1", "A1000"));
        index.insert(&f2, range("A1", "ZZZ9999"));
        index.insert(&f3, range("B60", "C70"));
        fn owners(index: &RectangleIndex, p: Position) -> Vec<String> {
            let mut found: Vec<String> =
                index.owners_containing(p).map(|a| a.to_string()).collect();
            found.sort();
            found
        }
        assert_eq!(owners(&index, (500, 1)), ["Z1", "Z2"]);
        assert_eq!(owners(&index, (65, 3)), ["Z2", "Z3"]);
        assert_eq!(owners(&index, (10_000, 1)), Vec::<String>::new());
        index.remove(&f1, &range("A1", "A1000"));
        index.remove(&f2, &range("A1", "ZZZ9999"));
        assert_eq!(owners(&index, (500, 1)), Vec::<String>::new());
        assert_eq!(owners(&index, (60, 2)), ["Z3"]);
    }
}
