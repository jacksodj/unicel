//! Dependency graph between cells, used to order recalculation.
//!
//! A formula depends on single cells (`=A1 * 2`) and on rectangles
//! (`=SUM(A1:A1000)`). A rectangle is recorded once, as a rectangle, not as
//! one edge per cell inside it (decision D6 used to expand it), so a formula
//! over `A1:ZZZ9999` costs one entry whatever the rectangle's area. "Which
//! formulas depend on this cell" is answered by testing containment, so a
//! cell that did not exist when the formula was entered is still covered.
//!
//! The graph is generic over its nodes ([`GraphNode`]). A sheet uses plain
//! [`CellAddr`]es (one sheet, so the sheet part is `()`); the workbook uses
//! [`SheetCell`]s, so one graph holds every formula of every sheet and a
//! rectangle is a rectangle *on a sheet*. The algorithms (cycle detection,
//! calculation order) are the same for both.

use super::positions::{PositionIndex, RectangleIndex};
use crate::core::address::{CellAddr, CellRange};
use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;

/// A node of a [`DependencyGraph`]: a cell, on some sheet.
pub trait GraphNode: Clone + Eq + Hash + Debug {
    /// Which sheet a node is on. `()` for a graph of one sheet.
    type Sheet: Clone + Eq + Hash + Debug;

    /// The node's sheet.
    fn sheet(&self) -> Self::Sheet;

    /// The node's cell address on its sheet.
    fn addr(&self) -> &CellAddr;

    /// The node for `addr` on `sheet`.
    fn at(sheet: Self::Sheet, addr: CellAddr) -> Self;
}

impl GraphNode for CellAddr {
    type Sheet = ();

    fn sheet(&self) {}

    fn addr(&self) -> &CellAddr {
        self
    }

    fn at(_: (), addr: CellAddr) -> Self {
        addr
    }
}

/// A cell of a workbook: the sheet's index and the cell's address.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SheetCell {
    /// Index of the sheet in the workbook.
    pub sheet: usize,
    /// The cell on that sheet.
    pub addr: CellAddr,
}

impl SheetCell {
    /// The cell `addr` on sheet `sheet`.
    pub fn new(sheet: usize, addr: CellAddr) -> Self {
        Self { sheet, addr }
    }
}

impl GraphNode for SheetCell {
    type Sheet = usize;

    fn sheet(&self) -> usize {
        self.sheet
    }

    fn addr(&self) -> &CellAddr {
        &self.addr
    }

    fn at(sheet: usize, addr: CellAddr) -> Self {
        Self { sheet, addr }
    }
}

#[derive(Debug, Clone)]
pub struct DependencyGraph<N: GraphNode = CellAddr> {
    /// Maps a cell to the single cells it depends on
    dependencies: HashMap<N, HashSet<N>>,

    /// Maps a cell to the cells that depend on it as a single cell
    dependents: HashMap<N, HashSet<N>>,

    /// Maps a cell to the rectangles it depends on (no duplicates)
    range_dependencies: HashMap<N, Vec<(N::Sheet, CellRange)>>,

    /// The same rectangles, per sheet, searchable by a position they contain
    range_index: HashMap<N::Sheet, RectangleIndex<N>>,

    /// Every cell with a position that depends on anything, per sheet: the
    /// cells a path through the graph can continue from when it enters a
    /// rectangle
    readers: HashMap<N::Sheet, PositionIndex<N>>,
}

impl<N: GraphNode> Default for DependencyGraph<N> {
    fn default() -> Self {
        Self {
            dependencies: HashMap::new(),
            dependents: HashMap::new(),
            range_dependencies: HashMap::new(),
            range_index: HashMap::new(),
            readers: HashMap::new(),
        }
    }
}

impl DependencyGraph<CellAddr> {
    /// Add a dependency on every cell of a rectangle of the sheet, present
    /// or future: `cell` is recalculated when any address inside `range`
    /// changes. Costs one entry, whatever the rectangle's area.
    pub fn add_range_dependency(&mut self, cell: CellAddr, range: CellRange) {
        self.add_sheet_range_dependency(cell, (), range);
    }

    /// Get the rectangles that this cell depends on.
    pub fn get_range_dependencies(&self, cell: &CellAddr) -> Vec<CellRange> {
        self.get_sheet_range_dependencies(cell)
            .into_iter()
            .map(|((), range)| range)
            .collect()
    }
}

impl<N: GraphNode> DependencyGraph<N> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a dependency: `cell` depends on `depends_on`
    pub fn add_dependency(&mut self, cell: N, depends_on: N) {
        self.note_reader(&cell);
        self.dependencies
            .entry(cell.clone())
            .or_default()
            .insert(depends_on.clone());

        self.dependents.entry(depends_on).or_default().insert(cell);
    }

    /// Add a dependency on every cell of a rectangle on `sheet`, present or
    /// future: `cell` is recalculated when any address inside `range` on
    /// that sheet changes. Costs one entry, whatever the rectangle's area.
    pub fn add_sheet_range_dependency(&mut self, cell: N, sheet: N::Sheet, range: CellRange) {
        let ranges = self.range_dependencies.entry(cell.clone()).or_default();
        let entry = (sheet.clone(), range);
        if ranges.contains(&entry) {
            return;
        }
        ranges.push(entry);
        self.range_index
            .entry(sheet)
            .or_default()
            .insert(&cell, range);
        self.note_reader(&cell);
    }

    fn note_reader(&mut self, cell: &N) {
        if let Some(position) = cell.addr().position() {
            self.readers
                .entry(cell.sheet())
                .or_default()
                .insert(position, cell.clone());
        }
    }

    /// Remove all dependencies for a cell
    pub fn remove_dependencies(&mut self, cell: &N) {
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
            for (sheet, range) in &ranges {
                if let Some(index) = self.range_index.get_mut(sheet) {
                    index.remove(cell, range);
                }
            }
        }
        if let Some(position) = cell.addr().position() {
            if let Some(readers) = self.readers.get_mut(&cell.sheet()) {
                readers.remove(&position);
            }
        }
    }

    /// Get the single cells that this cell depends on. Rectangles are
    /// reported by [`DependencyGraph::get_sheet_range_dependencies`].
    pub fn get_dependencies(&self, cell: &N) -> HashSet<N> {
        self.dependencies.get(cell).cloned().unwrap_or_default()
    }

    /// Get the rectangles that this cell depends on, with their sheets.
    pub fn get_sheet_range_dependencies(&self, cell: &N) -> Vec<(N::Sheet, CellRange)> {
        self.range_dependencies
            .get(cell)
            .cloned()
            .unwrap_or_default()
    }

    /// Get cells that depend on this cell, directly or through a rectangle
    /// that contains it.
    pub fn get_dependents(&self, cell: &N) -> HashSet<N> {
        let mut found = HashSet::new();
        self.for_each_dependent(cell, |dependent| {
            found.insert(dependent.clone());
        });
        found
    }

    fn for_each_dependent(&self, cell: &N, mut visit: impl FnMut(&N)) {
        if let Some(dependents) = self.dependents.get(cell) {
            dependents.iter().for_each(&mut visit);
        }
        if let (Some(position), Some(index)) =
            (cell.addr().position(), self.range_index.get(&cell.sheet()))
        {
            index.owners_containing(position).for_each(&mut visit);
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
    pub fn has_circular_reference(&self, start: &N) -> bool {
        let mut visited = HashSet::new();
        let mut stack = vec![start.clone()];
        let start_sheet = start.sheet();
        let start_position = start.addr().position();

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
            for (sheet, range) in self.range_dependencies.get(&cell).into_iter().flatten() {
                if *sheet == start_sheet
                    && start_position.is_some_and(|(row, col)| range.contains_position(row, col))
                {
                    return true;
                }
                for (_, reader) in self
                    .readers
                    .get(sheet)
                    .into_iter()
                    .flat_map(|r| r.in_rect(range))
                {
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
    pub fn calculation_order(&self, changed_cells: &[N]) -> Vec<N> {
        // First, collect all cells that need recalculation (changed cells + their dependents)
        let mut to_recalc = HashSet::new();
        let mut stack: Vec<N> = changed_cells.to_vec();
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

        // The cells to recalculate, by sheet and position, so a rectangle
        // can find the ones inside it
        let mut positions: HashMap<N::Sheet, PositionIndex<N>> = HashMap::new();
        for cell in &to_recalc {
            if let Some(position) = cell.addr().position() {
                positions
                    .entry(cell.sheet())
                    .or_default()
                    .insert(position, cell.clone());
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
        cell: &N,
        visited: &mut HashSet<N>,
        temp_mark: &mut HashSet<N>,
        order: &mut Vec<N>,
        scope: &Recalc<'_, N>,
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
        for (sheet, range) in self.range_dependencies.get(cell).into_iter().flatten() {
            let Some(positions) = scope.positions.get(sheet) else {
                continue;
            };
            for (_, dep) in positions.in_rect(range) {
                self.topological_sort(dep, visited, temp_mark, order, scope);
            }
        }

        temp_mark.remove(cell);
        visited.insert(cell.clone());
        order.push(cell.clone());
    }
}

/// The cells one recalculation covers.
struct Recalc<'a, N: GraphNode> {
    to_recalc: &'a HashSet<N>,
    positions: &'a HashMap<N::Sheet, PositionIndex<N>>,
}
