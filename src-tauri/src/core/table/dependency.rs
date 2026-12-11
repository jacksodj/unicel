//! Dependency graph between cells, used to order recalculation.

use crate::core::address::CellAddr;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub struct DependencyGraph {
    /// Maps a cell to the cells it depends on
    dependencies: HashMap<CellAddr, HashSet<CellAddr>>,

    /// Maps a cell to the cells that depend on it
    dependents: HashMap<CellAddr, HashSet<CellAddr>>,
}

impl DependencyGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a dependency: `cell` depends on `depends_on`
    pub fn add_dependency(&mut self, cell: CellAddr, depends_on: CellAddr) {
        self.dependencies
            .entry(cell.clone())
            .or_default()
            .insert(depends_on.clone());

        self.dependents.entry(depends_on).or_default().insert(cell);
    }

    /// Remove all dependencies for a cell
    pub fn remove_dependencies(&mut self, cell: &CellAddr) {
        // Remove from dependencies map
        if let Some(deps) = self.dependencies.remove(cell) {
            // Remove from dependents of each dependency
            for dep in deps {
                if let Some(dependents) = self.dependents.get_mut(&dep) {
                    dependents.remove(cell);
                }
            }
        }
    }

    /// Get cells that this cell depends on
    pub fn get_dependencies(&self, cell: &CellAddr) -> HashSet<CellAddr> {
        self.dependencies.get(cell).cloned().unwrap_or_default()
    }

    /// Get cells that depend on this cell
    pub fn get_dependents(&self, cell: &CellAddr) -> HashSet<CellAddr> {
        self.dependents.get(cell).cloned().unwrap_or_default()
    }

    /// Check for circular references starting from a cell
    pub fn has_circular_reference(&self, start: &CellAddr) -> bool {
        let mut visited = HashSet::new();
        let mut stack = vec![start.clone()];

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
        }

        false
    }

    /// Get the calculation order (topological sort)
    /// Returns cells in dependency order (cells with no deps first)
    pub fn calculation_order(&self, changed_cells: &[CellAddr]) -> Vec<CellAddr> {
        // First, collect all cells that need recalculation (changed cells + their dependents)
        let mut to_recalc = HashSet::new();
        for cell in changed_cells {
            self.collect_affected_cells(cell, &mut to_recalc);
        }

        // Now do topological sort on these cells
        let mut order = Vec::new();
        let mut visited = HashSet::new();
        let mut temp_mark = HashSet::new();

        for cell in &to_recalc {
            if !visited.contains(cell) {
                self.topological_sort(cell, &mut visited, &mut temp_mark, &mut order, &to_recalc);
            }
        }

        order
    }

    /// Collect all cells affected by a change (the cell and all its dependents recursively)
    fn collect_affected_cells(&self, cell: &CellAddr, affected: &mut HashSet<CellAddr>) {
        if affected.contains(cell) {
            return;
        }
        affected.insert(cell.clone());

        // Add all dependents recursively
        if let Some(deps) = self.dependents.get(cell) {
            for dep in deps {
                self.collect_affected_cells(dep, affected);
            }
        }
    }

    /// Topological sort using DFS
    /// Visits dependencies before the cell itself
    fn topological_sort(
        &self,
        cell: &CellAddr,
        visited: &mut HashSet<CellAddr>,
        temp_mark: &mut HashSet<CellAddr>,
        order: &mut Vec<CellAddr>,
        to_recalc: &HashSet<CellAddr>,
    ) {
        if visited.contains(cell) {
            return;
        }

        if temp_mark.contains(cell) {
            // Circular dependency detected, but we already check for this when setting formulas
            return;
        }

        temp_mark.insert(cell.clone());

        // Visit all dependencies first (cells this cell depends on)
        if let Some(deps) = self.dependencies.get(cell) {
            for dep in deps {
                // Only visit if this dependency is in our recalculation set
                if to_recalc.contains(dep) {
                    self.topological_sort(dep, visited, temp_mark, order, to_recalc);
                }
            }
        }

        temp_mark.remove(cell);
        visited.insert(cell.clone());
        order.push(cell.clone());
    }
}
