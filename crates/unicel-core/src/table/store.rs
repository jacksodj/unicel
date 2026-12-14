//! Cell storage for a sheet: a map from address to cell, plus an ordered
//! index of positions so a rectangle's cells can be listed without visiting
//! the rectangle.

use super::positions::PositionIndex;
use crate::core::address::{CellAddr, CellRange};
use crate::core::cell::Cell;
use std::collections::hash_map;
use std::collections::HashMap;

/// The cells of a sheet.
///
/// The map is the source of truth. The index holds the address of every
/// cell whose column is written canonically (see [`CellAddr::position`]),
/// which is every cell a rectangle can reach; it is kept in step by routing
/// every insertion and removal through this type.
#[derive(Debug, Clone, Default)]
pub(crate) struct CellStore {
    cells: HashMap<CellAddr, Cell>,
    index: PositionIndex<CellAddr>,
}

impl CellStore {
    pub(crate) fn get(&self, addr: &CellAddr) -> Option<&Cell> {
        self.cells.get(addr)
    }

    /// Mutable access to a cell's contents (its address cannot change).
    pub(crate) fn get_mut(&mut self, addr: &CellAddr) -> Option<&mut Cell> {
        self.cells.get_mut(addr)
    }

    pub(crate) fn insert(&mut self, addr: CellAddr, cell: Cell) -> Option<Cell> {
        match self.cells.entry(addr) {
            // Replacing a cell (the common case: an edit, a recalculation)
            // leaves the index as it is.
            hash_map::Entry::Occupied(mut entry) => Some(entry.insert(cell)),
            hash_map::Entry::Vacant(entry) => {
                if let Some(position) = entry.key().position() {
                    self.index.insert(position, entry.key().clone());
                }
                entry.insert(cell);
                None
            }
        }
    }

    pub(crate) fn remove(&mut self, addr: &CellAddr) -> Option<Cell> {
        let removed = self.cells.remove(addr);
        if removed.is_some() {
            if let Some(position) = addr.position() {
                self.index.remove(&position);
            }
        }
        removed
    }

    pub(crate) fn clear(&mut self) {
        self.cells.clear();
        self.index.clear();
    }

    pub(crate) fn len(&self) -> usize {
        self.cells.len()
    }

    pub(crate) fn iter(&self) -> hash_map::Iter<'_, CellAddr, Cell> {
        self.cells.iter()
    }

    pub(crate) fn keys(&self) -> hash_map::Keys<'_, CellAddr, Cell> {
        self.cells.keys()
    }

    /// The cells inside `range`, row by row, left to right. Costs one
    /// step per cell returned, one ordered seek per column of the range that
    /// also holds cells outside it, and sorting the cells into row order
    /// when the range is wider than one column; empty space inside the
    /// rectangle costs nothing.
    pub(crate) fn in_rect(&self, range: &CellRange) -> Vec<(&CellAddr, &Cell)> {
        let mut found: Vec<((usize, usize), &CellAddr)> = self.index.in_rect(range).collect();
        if range.width() > 1 {
            found.sort_unstable_by_key(|(position, _)| *position);
        }
        found
            .into_iter()
            .filter_map(|(_, addr)| self.cells.get_key_value(addr))
            .collect()
    }
}
