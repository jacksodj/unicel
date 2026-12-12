//! Dependency graph between cells, used to order recalculation.
//!
//! A formula depends on single cells (`=A1 * 2`) and on rectangles
//! (`=SUM(A1:A1000)`). A rectangle is recorded once, as a rectangle, not as
//! one edge per cell inside it (decision D6 used to expand it), so a formula
//! over `A1:ZZZ9999` costs one entry whatever the rectangle's area. "Which
//! formulas depend on this cell" is answered by testing containment, so a
//! cell that did not exist when the formula was entered is still covered.

use super::positions::{PositionIndex, RectangleIndex};
use crate::core::address::{CellAddr, CellRange};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, Clone)]
pub struct DependencyGraph {
    /// Maps a cell to the single cells it depends on
    dependencies: HashMap<CellAddr, HashSet<CellAddr>>,

    /// Maps a cell to the cells that depend on it as a single cell
    dependents: HashMap<CellAddr, HashSet<CellAddr>>,

    /// Maps a cell to the rectangles it depends on (no duplicates)
    range_dependencies: HashMap<CellAddr, Vec<CellRange>>,

    /// The same rectangles, searchable by a position they contain
    range_index: RectangleIndex,

    /// Every cell with a position that depends on anything: the cells a
    /// path through the graph can continue from when it enters a rectangle
    readers: PositionIndex<CellAddr>,
}

impl DependencyGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a dependency: `cell` depends on `depends_on`
    pub fn add_dependency(&mut self, cell: CellAddr, depends_on: CellAddr) {
        self.note_reader(&cell);
        self.dependencies
            .entry(cell.clone())
            .or_default()
            .insert(depends_on.clone());

        self.dependents.entry(depends_on).or_default().insert(cell);
    }

    /// Add a dependency on every cell of a rectangle, present or future:
    /// `cell` is recalculated when any address inside `range` changes.
    /// Costs one entry, whatever the rectangle's area.
    pub fn add_range_dependency(&mut self, cell: CellAddr, range: CellRange) {
        let ranges = self.range_dependencies.entry(cell.clone()).or_default();
        if ranges.contains(&range) {
            return;
        }
        ranges.push(range);
        self.range_index.insert(&cell, range);
        self.note_reader(&cell);
    }

    fn note_reader(&mut self, cell: &CellAddr) {
        if let Some(position) = cell.position() {
            self.readers.insert(position, cell.clone());
        }
    }

    /// Remove all dependencies for a cell
    pub fn remove_dependencies(&mut self, cell: &CellAddr) {
        // Remove from dependencies map
        if let Some(deps) = self.dependencies.remove(cell) {
            // Remove from dependents of each dependency
            for dep in deps {
                if let Some(dependents) = self.dependents.get_mut(&dep) {
                    dependents.remove(cell);
                    if dependents.is_empty() {
                        self.dependents.remove(&dep);
                    }
                }
            }
        }
        if let Some(ranges) = self.range_dependencies.remove(cell) {
            for range in &ranges {
                self.range_index.remove(cell, range);
            }
        }
        if let Some(position) = cell.position() {
            self.readers.remove(&position);
        }
    }

    /// Get the single cells that this cell depends on. Rectangles are
    /// reported by [`DependencyGraph::get_range_dependencies`].
    pub fn get_dependencies(&self, cell: &CellAddr) -> HashSet<CellAddr> {
        self.dependencies.get(cell).cloned().unwrap_or_default()
    }

    /// Get the rectangles that this cell depends on.
    pub fn get_range_dependencies(&self, cell: &CellAddr) -> Vec<CellRange> {
        self.range_dependencies
            .get(cell)
            .cloned()
            .unwrap_or_default()
    }

    /// Get cells that depend on this cell, directly or through a rectangle
    /// that contains it.
    pub fn get_dependents(&self, cell: &CellAddr) -> HashSet<CellAddr> {
        let mut found = HashSet::new();
        self.for_each_dependent(cell, |dependent| {
            found.insert(dependent.clone());
        });
        found
    }

    fn for_each_dependent(&self, cell: &CellAddr, mut visit: impl FnMut(&CellAddr)) {
        if let Some(dependents) = self.dependents.get(cell) {
            dependents.iter().for_each(&mut visit);
        }
        if let Some(position) = cell.position() {
            self.range_index
                .owners_containing(position)
                .for_each(&mut visit);
        }
    }

    /// Number of entries the graph holds: one per single-cell dependency
    /// and one per rectangle. A measure of its size for tests.
    pub fn edge_count(&self) -> usize {
        self.dependencies.values().map(HashSet::len).sum::<usize>()
            + self
                .range_dependencies
                .values()
                .map(Vec::len)
                .sum::<usize>()
    }

    /// Check for circular references starting from a cell
    pub fn has_circular_reference(&self, start: &CellAddr) -> bool {
        let mut visited = HashSet::new();
        let mut stack = vec![start.clone()];
        let start_position = start.position();

        while let Some(cell) = stack.pop() {
            if !visited.insert(cell.clone()) {
                // We've seen this cell before in this path
                if cell == *start {
                    return true;
                }
                continue;
            }

            // Add dependencies to explore
            if let Some(deps) = self.dependencies.get(&cell) {
                for dep in deps {
                    stack.push(dep.clone());
                }
            }
            // A rectangle leads to every cell inside it that itself depends
            // on something (cells that depend on nothing end every path),
            // and to the start if it lies inside (`A2 = SUM(A1:A3)`).
            for range in self.range_dependencies.get(&cell).into_iter().flatten() {
                if start_position.is_some_and(|(row, col)| range.contains_position(row, col)) {
                    return true;
                }
                for (_, reader) in self.readers.in_rect(range) {
                    if !visited.contains(reader) {
                        stack.push(reader.clone());
                    }
                }
            }
        }

        false
    }

    /// Get the calculation order (topological sort)
    /// Returns cells in dependency order (cells with no deps first)
    pub fn calculation_order(&self, changed_cells: &[CellAddr]) -> Vec<CellAddr> {
        // First, collect all cells that need recalculation (changed cells + their dependents)
        let mut to_recalc = HashSet::new();
        let mut stack: Vec<CellAddr> = changed_cells.to_vec();
        while let Some(cell) = stack.pop() {
            if to_recalc.contains(&cell) {
                continue;
            }
            self.for_each_dependent(&cell, |dependent| {
                if !to_recalc.contains(dependent) {
                    stack.push(dependent.clone());
                }
            });
            to_recalc.insert(cell);
        }

        // The cells to recalculate, by position, so a rectangle can find
        // the ones inside it
        let mut positions = PositionIndex::default();
        for cell in &to_recalc {
            if let Some(position) = cell.position() {
                positions.insert(position, cell.clone());
            }
        }

        // Now do topological sort on these cells
        let mut order = Vec::new();
        let mut visited = HashSet::new();
        let mut temp_mark = HashSet::new();
        let scope = Recalc {
            to_recalc: &to_recalc,
            positions: &positions,
        };

        for cell in &to_recalc {
            if !visited.contains(cell) {
                self.topological_sort(cell, &mut visited, &mut temp_mark, &mut order, &scope);
            }
        }

        order
    }

    /// Topological sort using DFS
    /// Visits dependencies before the cell itself
    fn topological_sort(
        &self,
        cell: &CellAddr,
        visited: &mut HashSet<CellAddr>,
        temp_mark: &mut HashSet<CellAddr>,
        order: &mut Vec<CellAddr>,
        scope: &Recalc<'_>,
    ) {
        if visited.contains(cell) {
            return;
        }

        if temp_mark.contains(cell) {
            // Circular dependency detected, but we already check for this when setting formulas
            return;
        }

        temp_mark.insert(cell.clone());

        // Visit all dependencies first (cells this cell depends on), but
        // only those in the recalculation set
        if let Some(deps) = self.dependencies.get(cell) {
            for dep in deps {
                if scope.to_recalc.contains(dep) {
                    self.topological_sort(dep, visited, temp_mark, order, scope);
                }
            }
        }
        for range in self.range_dependencies.get(cell).into_iter().flatten() {
            for (_, dep) in scope.positions.in_rect(range) {
                self.topological_sort(dep, visited, temp_mark, order, scope);
            }
        }

        temp_mark.remove(cell);
        visited.insert(cell.clone());
        order.push(cell.clone());
    }
}

/// The cells one recalculation covers.
struct Recalc<'a> {
    to_recalc: &'a HashSet<CellAddr>,
    positions: &'a PositionIndex<CellAddr>,
}
