//! A sheet: cell storage, the dependency graph between cells, and
//! recalculation. Formula evaluation itself lives in `core::formula`; the
//! sheet only supplies cell values through [`EvalContext`].

use super::dependency::DependencyGraph;
use super::store::CellStore;
use crate::core::address::{column_to_number, number_to_column, AddressError, CellRange};
use crate::core::cell::{Cell, CellValue};
use crate::core::formula::rewrite::{
    delete_column_in_expr, delete_row_in_expr, shift_expr_columns, shift_expr_rows,
};
use crate::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, EvalValue, Evaluator, Expr,
};
use crate::core::units::{Unit, UnitLibrary};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub use crate::core::address::CellAddr;

#[derive(Debug, Error)]
pub enum SheetError {
    #[error("Invalid cell reference: {0}")]
    InvalidCellRef(String),

    #[error("Circular reference detected involving cell {0}")]
    CircularReference(String),

    #[error("Parse error: {0}")]
    ParseError(String),

    #[error("Evaluation error: {0}")]
    EvalError(#[from] EvalError),
}

impl From<AddressError> for SheetError {
    fn from(error: AddressError) -> Self {
        SheetError::InvalidCellRef(error.0)
    }
}

fn col_letter_to_num(col: &str) -> Result<usize, String> {
    column_to_number(col).map_err(|e| e.to_string())
}

fn col_num_to_letter(num: usize) -> Result<String, String> {
    number_to_column(num).map_err(|e| e.to_string())
}

/// A spreadsheet sheet
#[derive(Debug)]
pub struct Sheet {
    /// Sheet name
    name: String,

    /// Cell storage, with an ordered index for range scans
    cells: CellStore,

    /// Dependency graph
    dependencies: DependencyGraph,

    /// Unit library for conversions
    library: UnitLibrary,

    /// Column widths (in pixels)
    column_widths: HashMap<String, f64>,

    /// Row heights (in pixels)
    row_heights: HashMap<usize, f64>,

    /// Formula cells whose dependencies could not be registered because
    /// they would close a cycle. They are kept (a file is never silently
    /// emptied) but recalculation gives them a circular-reference error
    /// instead of evaluating them.
    circular: HashSet<CellAddr>,
}

impl Sheet {
    pub fn new() -> Self {
        Self::with_name("Sheet1")
    }

    pub fn with_name(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cells: CellStore::default(),
            dependencies: DependencyGraph::new(),
            library: UnitLibrary::new(),
            column_widths: HashMap::new(),
            row_heights: HashMap::new(),
            circular: HashSet::new(),
        }
    }

    /// Get the sheet name
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Set the sheet name
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Get a cell
    pub fn get(&self, addr: &CellAddr) -> Option<&Cell> {
        self.cells.get(addr)
    }

    /// Get a mutable reference to a cell
    pub fn get_mut(&mut self, addr: &CellAddr) -> Option<&mut Cell> {
        self.cells.get_mut(addr)
    }

    /// Get the stored cells inside the rectangle spanned by two corners,
    /// in row-major order. Addresses with no cell are skipped.
    ///
    /// The cost follows the cells returned, not the rectangle's area:
    /// `A1:ZZZ9999` over a sheet of ten cells looks at ten cells.
    pub fn get_range(&self, start: &CellAddr, end: &CellAddr) -> Vec<(CellAddr, &Cell)> {
        let Ok(range) = CellRange::new(start, end) else {
            return Vec::new();
        };
        self.cells
            .in_rect(&range)
            .into_iter()
            .map(|(addr, cell)| (addr.clone(), cell))
            .collect()
    }

    /// Remove a cell
    pub fn remove(&mut self, addr: &CellAddr) -> Option<Cell> {
        self.dependencies.remove_dependencies(addr);
        self.circular.remove(addr);
        self.cells.remove(addr)
    }

    /// Clear all cells
    pub fn clear(&mut self) {
        self.cells.clear();
        self.dependencies = DependencyGraph::new();
        self.circular.clear();
    }

    /// Get all non-empty cell addresses
    pub fn cell_addresses(&self) -> Vec<CellAddr> {
        self.cells.keys().cloned().collect()
    }

    /// Get the count of non-empty cells
    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Set a cell with a direct value
    pub fn set(&mut self, addr: CellAddr, cell: Cell) -> Result<(), SheetError> {
        self.set_with_named_ranges(addr, cell, None)
    }

    /// Set a cell with named range context for dependency tracking
    pub fn set_with_named_ranges(
        &mut self,
        addr: CellAddr,
        cell: Cell,
        named_range_mapping: Option<&HashMap<String, CellAddr>>,
    ) -> Result<(), SheetError> {
        // If the cell has a formula, extract dependencies
        if let Some(formula) = cell.formula() {
            self.update_dependencies(&addr, formula, named_range_mapping)?;
        } else {
            // Clear dependencies if no formula
            self.dependencies.remove_dependencies(&addr);
        }

        self.circular.remove(&addr);
        self.cells.insert(addr, cell);
        Ok(())
    }

    /// Store a cell without registering its dependencies.
    ///
    /// For bulk loading, where named references are not known until every
    /// cell is in place: call [`Sheet::rebuild_dependencies_with_named_ranges`]
    /// once afterwards. Until then the dependency graph does not know the
    /// cell's formula.
    pub fn set_deferred(&mut self, addr: CellAddr, cell: Cell) {
        self.dependencies.remove_dependencies(&addr);
        self.circular.remove(&addr);
        self.cells.insert(addr, cell);
    }

    /// Addresses of every cell that holds a formula.
    pub fn formula_addresses(&self) -> Vec<CellAddr> {
        self.cells
            .iter()
            .filter(|(_, cell)| cell.formula().is_some())
            .map(|(addr, _)| addr.clone())
            .collect()
    }

    /// Formula cells kept out of recalculation because their formula closes
    /// a cycle (see [`Sheet::rebuild_dependencies_with_named_ranges`]).
    pub fn circular_cells(&self) -> Vec<CellAddr> {
        let mut cells: Vec<CellAddr> = self.circular.iter().cloned().collect();
        cells.sort();
        cells
    }

    /// Update dependencies for a formula
    fn update_dependencies(
        &mut self,
        addr: &CellAddr,
        formula: &str,
        named_range_mapping: Option<&HashMap<String, CellAddr>>,
    ) -> Result<(), SheetError> {
        // Parse formula and extract cell references
        let expr = parse_formula(formula).map_err(|e| SheetError::ParseError(e.to_string()))?;

        let refs = extract_cell_refs(&expr, named_range_mapping);

        // Replace the existing dependencies, remembering them in case the
        // new formula is rejected
        let previous = References {
            cells: self.dependencies.get_dependencies(addr),
            ranges: self.dependencies.get_range_dependencies(addr),
        };
        self.dependencies.remove_dependencies(addr);
        self.register(addr, refs);

        // Check for circular references. A rejected formula leaves the
        // graph as it was, so the cell's current formula keeps updating.
        if self.dependencies.has_circular_reference(addr) {
            self.dependencies.remove_dependencies(addr);
            self.register(addr, previous);
            return Err(SheetError::CircularReference(addr.to_string()));
        }

        Ok(())
    }

    fn register(&mut self, addr: &CellAddr, refs: References) {
        for dep in refs.cells {
            self.dependencies.add_dependency(addr.clone(), dep);
        }
        for range in refs.ranges {
            self.dependencies.add_range_dependency(addr.clone(), range);
        }
    }

    /// Number of entries in the dependency graph: one per single-cell
    /// reference and one per range, whatever its area. For tests and
    /// diagnostics.
    pub fn dependency_edge_count(&self) -> usize {
        self.dependencies.edge_count()
    }

    /// Evaluate a formula in the context of this sheet
    pub fn evaluate_formula(&self, formula: &str) -> Result<(CellValue, Unit), SheetError> {
        self.evaluate_formula_with_named_refs(formula, None)
    }

    /// Evaluate a formula with named range context
    pub fn evaluate_formula_with_named_refs(
        &self,
        formula: &str,
        named_refs: Option<&HashMap<String, (f64, Unit)>>,
    ) -> Result<(CellValue, Unit), SheetError> {
        let result = self.evaluate_expr(formula, named_refs)?;
        let cell_value = match result.value {
            EvalValue::Number(n) => CellValue::Number(n),
            EvalValue::Text(s) => CellValue::Text(s),
        };
        Ok((cell_value, result.unit))
    }

    /// Evaluate a formula and keep the whole result, including the warning
    /// a fail-soft operation (such as adding incompatible units) raised.
    pub fn evaluate_formula_result(
        &self,
        formula: &str,
        named_refs: Option<&HashMap<String, (f64, Unit)>>,
    ) -> Result<EvalResult, SheetError> {
        self.evaluate_expr(formula, named_refs)
    }

    /// Evaluate an already parsed expression against this sheet, exactly as
    /// a formula cell holding it would be evaluated. Tools that need the
    /// engine's verdict on part of a formula (the Excel exporter asks for
    /// the unit of each operand) use this.
    pub fn evaluate_expr_result(
        &self,
        expr: &Expr,
        named_refs: Option<&HashMap<String, (f64, Unit)>>,
    ) -> Result<EvalResult, EvalError> {
        let context = SheetContext {
            sheet: self,
            named_refs,
        };
        Evaluator::with_context(&self.library, &context).eval(expr)
    }

    fn evaluate_expr(
        &self,
        formula: &str,
        named_refs: Option<&HashMap<String, (f64, Unit)>>,
    ) -> Result<EvalResult, SheetError> {
        let expr = parse_formula(formula).map_err(|e| SheetError::ParseError(e.to_string()))?;
        Ok(self.evaluate_expr_result(&expr, named_refs)?)
    }

    /// Recalculate cells that depend on changed cells
    pub fn recalculate(&mut self, changed: &[CellAddr]) -> Result<(), SheetError> {
        self.recalculate_with_named_refs(changed, None)
    }

    /// Recalculate cells with named range context
    pub fn recalculate_with_named_refs(
        &mut self,
        changed: &[CellAddr],
        named_refs: Option<&HashMap<String, (f64, Unit)>>,
    ) -> Result<(), SheetError> {
        let order = self.dependencies.calculation_order(changed);

        for addr in order {
            if let Some(cell) = self.cells.get(&addr).cloned() {
                if self.circular.contains(&addr) {
                    let mut updated_cell = cell;
                    updated_cell.set_warning(None);
                    updated_cell.set_error(
                        "#REF!",
                        SheetError::CircularReference(addr.to_string()).to_string(),
                    );
                    self.cells.insert(addr, updated_cell);
                    continue;
                }
                if let Some(formula) = cell.formula() {
                    match self.evaluate_formula_result(formula, named_refs) {
                        Ok(result) => {
                            let mut updated_cell = cell;
                            updated_cell.set_value(match result.value {
                                EvalValue::Number(n) => CellValue::Number(n),
                                EvalValue::Text(s) => CellValue::Text(s),
                            });
                            updated_cell.set_storage_unit(result.unit);
                            updated_cell.set_warning(result.warning);
                            self.cells.insert(addr, updated_cell);
                        }
                        Err(e) => {
                            let mut updated_cell = cell;
                            updated_cell.set_warning(None);
                            let code = match &e {
                                SheetError::EvalError(error) => error.excel_code(),
                                SheetError::InvalidCellRef(_)
                                | SheetError::CircularReference(_) => "#REF!",
                                SheetError::ParseError(_) => "#NAME?",
                            };
                            updated_cell.set_error(code, e.to_string());
                            self.cells.insert(addr, updated_cell);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    // Column and row sizing methods

    /// Set the width of a column (in pixels)
    pub fn set_column_width(&mut self, col: String, width: f64) {
        self.column_widths.insert(col, width);
    }

    /// Get the width of a column (returns None if using default width)
    pub fn get_column_width(&self, col: &str) -> Option<f64> {
        self.column_widths.get(col).copied()
    }

    /// Get all custom column widths
    pub fn get_all_column_widths(&self) -> &HashMap<String, f64> {
        &self.column_widths
    }

    /// Set the height of a row (in pixels)
    pub fn set_row_height(&mut self, row: usize, height: f64) {
        self.row_heights.insert(row, height);
    }

    /// Get the height of a row (returns None if using default height)
    pub fn get_row_height(&self, row: usize) -> Option<f64> {
        self.row_heights.get(&row).copied()
    }

    /// Get all custom row heights
    pub fn get_all_row_heights(&self) -> &HashMap<usize, f64> {
        &self.row_heights
    }

    /// Insert a column before the specified column
    pub fn insert_column_before(&mut self, col: &str) -> Result<(), String> {
        let target_col_num = col_letter_to_num(col)?;

        // Step 1: Shift all cells at or after target column to the right
        let mut cells_to_shift: Vec<(CellAddr, Cell)> = self
            .cells
            .iter()
            .filter(|(addr, _)| col_letter_to_num(&addr.col).unwrap_or(0) >= target_col_num)
            .map(|(addr, cell)| (addr.clone(), cell.clone()))
            .collect();

        // Sort by column number in descending order (shift from right to left to avoid conflicts)
        cells_to_shift.sort_by(|a, b| {
            let col_a = col_letter_to_num(&a.0.col).unwrap_or(0);
            let col_b = col_letter_to_num(&b.0.col).unwrap_or(0);
            col_b.cmp(&col_a) // Descending order
        });

        for (old_addr, cell) in cells_to_shift {
            let old_col_num = col_letter_to_num(&old_addr.col)?;
            let new_col = col_num_to_letter(old_col_num + 1)?;
            let new_addr = CellAddr::new(new_col, old_addr.row);

            self.cells.remove(&old_addr);
            self.cells.insert(new_addr, cell);
        }

        // Step 2: Shift column widths (process in reverse order to avoid conflicts)
        let mut widths_to_shift: Vec<(String, f64)> = self
            .column_widths
            .iter()
            .filter(|(col_str, _)| col_letter_to_num(col_str).unwrap_or(0) >= target_col_num)
            .map(|(col_str, width)| (col_str.clone(), *width))
            .collect();

        // Sort by column number in descending order (shift from right to left)
        widths_to_shift.sort_by(|a, b| {
            let col_a = col_letter_to_num(&a.0).unwrap_or(0);
            let col_b = col_letter_to_num(&b.0).unwrap_or(0);
            col_b.cmp(&col_a) // Descending order
        });

        for (old_col, width) in widths_to_shift {
            let old_col_num = col_letter_to_num(&old_col)?;
            let new_col = col_num_to_letter(old_col_num + 1)?;
            self.column_widths.remove(&old_col);
            self.column_widths.insert(new_col, width);
        }

        // Step 3: Update all formulas
        self.update_formulas_for_column_shift(target_col_num, 1)?;

        // Step 4: Rebuild dependency graph
        self.rebuild_dependencies()?;

        Ok(())
    }

    /// Insert a column after the specified column
    pub fn insert_column_after(&mut self, col: &str) -> Result<(), String> {
        let col_num = col_letter_to_num(col)?;
        let next_col = col_num_to_letter(col_num + 1)?;
        self.insert_column_before(&next_col)
    }

    /// Insert a row before the specified row
    pub fn insert_row_before(&mut self, target_row: usize) -> Result<(), String> {
        // Step 1: Shift all cells at or after target row down (process in reverse order)
        let mut cells_to_shift: Vec<(CellAddr, Cell)> = self
            .cells
            .iter()
            .filter(|(addr, _)| addr.row >= target_row)
            .map(|(addr, cell)| (addr.clone(), cell.clone()))
            .collect();

        // Sort by row number in descending order (shift from bottom to top to avoid conflicts)
        cells_to_shift.sort_by_key(|entry| std::cmp::Reverse(entry.0.row));

        for (old_addr, cell) in cells_to_shift {
            let new_addr = CellAddr::new(&old_addr.col, old_addr.row + 1);
            self.cells.remove(&old_addr);
            self.cells.insert(new_addr, cell);
        }

        // Step 2: Shift row heights (process in reverse order to avoid conflicts)
        let mut heights_to_shift: Vec<(usize, f64)> = self
            .row_heights
            .iter()
            .filter(|(row, _)| **row >= target_row)
            .map(|(row, height)| (*row, *height))
            .collect();

        // Sort by row number in descending order
        heights_to_shift.sort_by_key(|entry| std::cmp::Reverse(entry.0));

        for (old_row, height) in heights_to_shift {
            self.row_heights.remove(&old_row);
            self.row_heights.insert(old_row + 1, height);
        }

        // Step 3: Update all formulas
        self.update_formulas_for_row_shift(target_row, 1)?;

        // Step 4: Rebuild dependency graph
        self.rebuild_dependencies()?;

        Ok(())
    }

    /// Insert a row after the specified row
    pub fn insert_row_after(&mut self, row: usize) -> Result<(), String> {
        self.insert_row_before(row + 1)
    }

    /// Delete a column
    pub fn delete_column(&mut self, col: &str) -> Result<(), String> {
        let target_col_num = col_letter_to_num(col)?;

        // Step 1: Remove all cells in the target column
        let cells_to_remove: Vec<CellAddr> = self
            .cells
            .keys()
            .filter(|addr| col_letter_to_num(&addr.col).unwrap_or(0) == target_col_num)
            .cloned()
            .collect();

        for addr in cells_to_remove {
            self.cells.remove(&addr);
        }

        // Step 2: Shift all cells after target column to the left, nearest
        // first (in any other order a moved cell overwrites one not yet moved)
        let mut cells_to_shift: Vec<(CellAddr, Cell)> = self
            .cells
            .iter()
            .filter(|(addr, _)| col_letter_to_num(&addr.col).unwrap_or(0) > target_col_num)
            .map(|(addr, cell)| (addr.clone(), cell.clone()))
            .collect();
        cells_to_shift.sort_by_key(|entry| col_letter_to_num(&entry.0.col).unwrap_or(0));

        for (old_addr, cell) in cells_to_shift {
            let old_col_num = col_letter_to_num(&old_addr.col)?;
            let new_col = col_num_to_letter(old_col_num - 1)?;
            let new_addr = CellAddr::new(new_col, old_addr.row);

            self.cells.remove(&old_addr);
            self.cells.insert(new_addr, cell);
        }

        // Step 3: Shift column widths
        self.column_widths.remove(col);

        let mut widths_to_shift: Vec<(String, f64)> = self
            .column_widths
            .iter()
            .filter(|(col_str, _)| col_letter_to_num(col_str).unwrap_or(0) > target_col_num)
            .map(|(col_str, width)| (col_str.clone(), *width))
            .collect();
        widths_to_shift.sort_by_key(|entry| col_letter_to_num(&entry.0).unwrap_or(0));

        for (old_col, width) in widths_to_shift {
            let old_col_num = col_letter_to_num(&old_col)?;
            let new_col = col_num_to_letter(old_col_num - 1)?;
            self.column_widths.remove(&old_col);
            self.column_widths.insert(new_col, width);
        }

        // Step 4: Update all formulas (shift left and mark deleted refs as #REF!)
        self.update_formulas_for_column_delete(target_col_num)?;

        // Step 5: Rebuild dependency graph
        self.rebuild_dependencies()?;

        Ok(())
    }

    /// Delete a row
    pub fn delete_row(&mut self, target_row: usize) -> Result<(), String> {
        // Step 1: Remove all cells in the target row
        let cells_to_remove: Vec<CellAddr> = self
            .cells
            .keys()
            .filter(|addr| addr.row == target_row)
            .cloned()
            .collect();

        for addr in cells_to_remove {
            self.cells.remove(&addr);
        }

        // Step 2: Shift all cells after target row up, nearest first (in any
        // other order a moved cell overwrites one not yet moved)
        let mut cells_to_shift: Vec<(CellAddr, Cell)> = self
            .cells
            .iter()
            .filter(|(addr, _)| addr.row > target_row)
            .map(|(addr, cell)| (addr.clone(), cell.clone()))
            .collect();
        cells_to_shift.sort_by_key(|entry| entry.0.row);

        for (old_addr, cell) in cells_to_shift {
            let new_addr = CellAddr::new(&old_addr.col, old_addr.row - 1);
            self.cells.remove(&old_addr);
            self.cells.insert(new_addr, cell);
        }

        // Step 3: Shift row heights
        self.row_heights.remove(&target_row);

        let mut heights_to_shift: Vec<(usize, f64)> = self
            .row_heights
            .iter()
            .filter(|(row, _)| **row > target_row)
            .map(|(row, height)| (*row, *height))
            .collect();
        heights_to_shift.sort_by_key(|entry| entry.0);

        for (old_row, height) in heights_to_shift {
            self.row_heights.remove(&old_row);
            self.row_heights.insert(old_row - 1, height);
        }

        // Step 4: Update all formulas (shift up and mark deleted refs as #REF!)
        self.update_formulas_for_row_delete(target_row)?;

        // Step 5: Rebuild dependency graph
        self.rebuild_dependencies()?;

        Ok(())
    }

    /// Update formulas when columns are shifted right
    fn update_formulas_for_column_shift(
        &mut self,
        from_col: usize,
        offset: isize,
    ) -> Result<(), String> {
        let cells_with_formulas: Vec<(CellAddr, String)> = self
            .cells
            .iter()
            .filter_map(|(addr, cell)| {
                cell.formula()
                    .map(|formula| (addr.clone(), formula.to_string()))
            })
            .collect();

        for (addr, formula) in cells_with_formulas {
            if let Ok(expr) = parse_formula(&formula) {
                let updated_expr = shift_expr_columns(&expr, from_col, offset);
                let updated_formula = format!("={}", updated_expr);

                self.replace_formula(&addr, updated_formula);
            }
        }

        Ok(())
    }

    /// Update formulas when rows are shifted down
    fn update_formulas_for_row_shift(
        &mut self,
        from_row: usize,
        offset: isize,
    ) -> Result<(), String> {
        let cells_with_formulas: Vec<(CellAddr, String)> = self
            .cells
            .iter()
            .filter_map(|(addr, cell)| {
                cell.formula()
                    .map(|formula| (addr.clone(), formula.to_string()))
            })
            .collect();

        for (addr, formula) in cells_with_formulas {
            if let Ok(expr) = parse_formula(&formula) {
                let updated_expr = shift_expr_rows(&expr, from_row, offset);
                let updated_formula = format!("={}", updated_expr);

                self.replace_formula(&addr, updated_formula);
            }
        }

        Ok(())
    }

    /// Update formulas when a column is deleted
    fn update_formulas_for_column_delete(&mut self, deleted_col: usize) -> Result<(), String> {
        let cells_with_formulas: Vec<(CellAddr, String)> = self
            .cells
            .iter()
            .filter_map(|(addr, cell)| {
                cell.formula()
                    .map(|formula| (addr.clone(), formula.to_string()))
            })
            .collect();

        for (addr, formula) in cells_with_formulas {
            if let Ok(expr) = parse_formula(&formula) {
                let updated_expr = delete_column_in_expr(&expr, deleted_col);
                let updated_formula = format!("={}", updated_expr);

                self.replace_formula(&addr, updated_formula);
            }
        }

        Ok(())
    }

    /// Update formulas when a row is deleted
    fn update_formulas_for_row_delete(&mut self, deleted_row: usize) -> Result<(), String> {
        let cells_with_formulas: Vec<(CellAddr, String)> = self
            .cells
            .iter()
            .filter_map(|(addr, cell)| {
                cell.formula()
                    .map(|formula| (addr.clone(), formula.to_string()))
            })
            .collect();

        for (addr, formula) in cells_with_formulas {
            if let Ok(expr) = parse_formula(&formula) {
                let updated_expr = delete_row_in_expr(&expr, deleted_row);
                let updated_formula = format!("={}", updated_expr);

                self.replace_formula(&addr, updated_formula);
            }
        }

        Ok(())
    }

    /// Give a cell new formula text, keeping its value, units and warning.
    ///
    /// A moved reference still reads the same cell, so the value stays
    /// right. (It used to be reset to empty, blanking every formula in the
    /// sheet on any row or column edit, since nothing here recalculates:
    /// that needs the workbook's named references.)
    fn replace_formula(&mut self, addr: &CellAddr, formula: String) {
        if let Some(cell) = self.cells.get_mut(addr) {
            let mut updated = Cell::with_formula(formula);
            updated.set_value(cell.value().clone());
            updated.set_storage_unit(cell.storage_unit().clone());
            if cell.display_unit() != cell.storage_unit() {
                updated.set_display_unit(Some(cell.display_unit().clone()));
            }
            updated.set_warning(cell.warning().map(str::to_string));
            *cell = updated;
        }
    }

    /// Rebuild dependency graph from all formulas
    fn rebuild_dependencies(&mut self) -> Result<(), String> {
        self.rebuild_dependencies_with_named_ranges(None);
        Ok(())
    }

    /// Re-register every formula cell's dependencies from scratch, with
    /// `named_range_mapping` (name to cell on this sheet) supplying the cells
    /// that named references read.
    ///
    /// A formula that cannot be registered is kept, never dropped:
    /// - one that does not parse gets no dependencies (recalculation gives
    ///   it a `#NAME?` error);
    /// - one whose dependencies would close a cycle gets none either and is
    ///   marked circular, so recalculation gives it a `#REF!` error rather
    ///   than evaluating it.
    ///
    /// Cells are registered in address order, so in a cycle the cell
    /// registered last is the one marked. Returns each cell that could not
    /// be registered, with the reason.
    pub fn rebuild_dependencies_with_named_ranges(
        &mut self,
        named_range_mapping: Option<&HashMap<String, CellAddr>>,
    ) -> Vec<(CellAddr, SheetError)> {
        self.dependencies = DependencyGraph::new();
        self.circular.clear();

        let mut cells_with_formulas: Vec<(CellAddr, String)> = self
            .cells
            .iter()
            .filter_map(|(addr, cell)| {
                cell.formula()
                    .map(|formula| (addr.clone(), formula.to_string()))
            })
            .collect();
        cells_with_formulas.sort_by(|a, b| a.0.cmp(&b.0));

        let mut problems = Vec::new();
        for (addr, formula) in cells_with_formulas {
            if let Err(error) = self.update_dependencies(&addr, &formula, named_range_mapping) {
                if matches!(error, SheetError::CircularReference(_)) {
                    self.circular.insert(addr.clone());
                }
                problems.push((addr, error));
            }
        }
        problems
    }
}

impl Default for Sheet {
    fn default() -> Self {
        Self::new()
    }
}

/// What a formula reads: single cells and rectangles.
struct References {
    cells: HashSet<CellAddr>,
    ranges: Vec<CellRange>,
}

/// Extract cell references from an expression. A range is kept as one
/// rectangle (decision D6 is met by containment in the dependency graph,
/// not by listing every cell), and a single reference that lies inside one
/// of the formula's rectangles, such as a range's own corners, is dropped
/// as already covered.
fn extract_cell_refs(
    expr: &Expr,
    named_range_mapping: Option<&HashMap<String, CellAddr>>,
) -> References {
    let mut cells = HashSet::new();
    let mut ranges: Vec<CellRange> = Vec::new();
    expr.walk(&mut |node| match node {
        Expr::CellRef { col, row } => {
            cells.insert(CellAddr::new(col.clone(), *row));
        }
        Expr::NamedRef { name } => {
            if let Some(addr) = named_range_mapping.and_then(|mapping| mapping.get(name)) {
                cells.insert(addr.clone());
            }
        }
        Expr::Range { start, end } => {
            if let (Expr::CellRef { col: c1, row: r1 }, Expr::CellRef { col: c2, row: r2 }) =
                (start.as_ref(), end.as_ref())
            {
                let corners = (
                    CellAddr::new(c1.clone(), *r1),
                    CellAddr::new(c2.clone(), *r2),
                );
                if let Ok(range) = CellRange::new(&corners.0, &corners.1) {
                    if !ranges.contains(&range) {
                        ranges.push(range);
                    }
                }
            }
        }
        _ => {}
    });
    cells.retain(|cell| {
        !cell
            .position()
            .is_some_and(|(row, col)| ranges.iter().any(|range| range.contains_position(row, col)))
    });
    References { cells, ranges }
}

/// Read-only view of a sheet (plus workbook-level names) for the evaluator.
struct SheetContext<'a> {
    sheet: &'a Sheet,
    named_refs: Option<&'a HashMap<String, (f64, Unit)>>,
}

/// What a stored cell holds, as the evaluator sees it.
fn cell_content(cell: &Cell) -> CellContent {
    match cell.value() {
        CellValue::Empty => CellContent::Empty,
        CellValue::Number(n) => CellContent::Number(*n, cell.storage_unit().clone()),
        CellValue::Text(text) => CellContent::Text(text.clone()),
        // Lead with the error's Excel code, so formulas that read
        // this cell (directly or through a range) fail the same way.
        CellValue::Error(e) => CellContent::Error(match cell.error_code() {
            Some(code) => format!("{}: {}", code, e),
            None => e.clone(),
        }),
    }
}

impl EvalContext for SheetContext<'_> {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self
            .sheet
            .get(addr)
            .map_or(CellContent::Missing, cell_content))
    }

    /// Only the stored cells inside the rectangle, found through the
    /// sheet's ordered index: the cost follows the cells returned, not the
    /// rectangle's area.
    fn range(&self, range: &CellRange) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        self.sheet
            .cells
            .in_rect(range)
            .into_iter()
            .map(|(addr, cell)| Ok((addr.clone(), cell_content(cell))))
            .collect()
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        let Some(named_refs) = self.named_refs else {
            return Err(EvalError::NamedRefNotFound(format!(
                "Named reference '{}' requires workbook context",
                name
            )));
        };
        named_refs
            .get(name)
            .map(|(value, unit)| EvalResult::new(*value, unit.clone()))
            .ok_or_else(|| {
                EvalError::NamedRefNotFound(format!("Named reference '{}' not found", name))
            })
    }
}

#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;
