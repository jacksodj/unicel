//! The workbook: sheets, named ranges and settings.
//!
//! Everything that can invalidate a named range (structural edits, deleting
//! a sheet, creating or renaming a name) goes through a `Workbook` method,
//! so names, dependency edges and results stay consistent with each other.
//!
//! # Dependencies across sheets
//! A formula can read its own sheet (`A1`), another sheet (`Sheet2!A1`,
//! `SUM('My Sheet'!A1:B3)`) and named cells on any sheet. The workbook keeps
//! one [`DependencyGraph`] over every formula of every sheet, keyed by
//! (sheet, cell), with rectangles recorded per sheet. Editing a cell
//! recalculates, in one topologically ordered pass, exactly the formulas
//! that read it on any sheet, directly, through a range or through a name,
//! transitively. A formula that would close a cycle anywhere in the
//! workbook is refused with the same circular-reference error a cycle on
//! one sheet gets. Each sheet also keeps its own graph of the references
//! that stay on it, so a [`Sheet`] used on its own behaves as before.

use crate::core::address::{column_to_number, number_to_column, CellRange};
use crate::core::cell::Cell;
use crate::core::formula::ast::sheet_names_match;
use crate::core::formula::rewrite::{
    delete_column_on, delete_row_on, remove_sheet_in_expr, rename_sheet_in_expr, shift_columns_on,
    shift_rows_on, EditedSheet,
};
use crate::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator, Expr, NumberFormat,
};
use crate::core::settings::{MetricSystem, SettingsError, UnitPreferences};
use crate::core::table::{
    references, CellAddr, DependencyGraph, Reference, Sheet, SheetCell, SheetError,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WorkbookError {
    #[error("Sheet not found: {0}")]
    SheetNotFound(String),

    #[error("Sheet name already exists: {0}")]
    SheetNameExists(String),

    #[error("Cannot remove the last sheet")]
    CannotRemoveLastSheet,

    #[error("Invalid sheet index: {0}")]
    InvalidSheetIndex(usize),

    #[error("Named range already exists: {0}")]
    NamedRangeExists(String),

    #[error("Named range not found: {0}")]
    NamedRangeNotFound(String),

    #[error("Invalid name: {0}")]
    InvalidName(String),

    #[error("Name '{name}' would make a circular reference at cell {cell}")]
    CircularName { name: String, cell: String },

    #[error("Invalid row or column edit: {0}")]
    InvalidStructuralEdit(String),

    #[error(transparent)]
    Sheet(#[from] SheetError),
}

/// Display preference for units
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DisplayPreference {
    /// Display units as entered (no conversion)
    #[default]
    AsEntered,
    /// Prefer metric units (m, kg, etc.)
    Metric,
    /// Prefer imperial units (ft, lb, etc.)
    Imperial,
}

impl DisplayPreference {
    /// The preference's name as the frontend sends it and `.usheet` stores
    /// it: `"AsEntered"`, `"Metric"` or `"Imperial"`.
    pub fn name(self) -> &'static str {
        match self {
            Self::AsEntered => "AsEntered",
            Self::Metric => "Metric",
            Self::Imperial => "Imperial",
        }
    }

    /// The preference with this [name](DisplayPreference::name) (exact,
    /// case-sensitive), or `None`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "AsEntered" => Some(Self::AsEntered),
            "Metric" => Some(Self::Metric),
            "Imperial" => Some(Self::Imperial),
            _ => None,
        }
    }
}

/// Workbook settings. The workbook owns its display mode and unit
/// preferences, and both are saved with it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkbookSettings {
    /// Display preference for units
    pub display_preference: DisplayPreference,

    /// Preferred display units, rate period, currency and display currency
    /// rates.
    #[serde(default)]
    pub unit_preferences: UnitPreferences,

    /// Auto-recalculate on cell change
    pub auto_recalculate: bool,

    /// Show warnings for unit mismatches
    pub show_warnings: bool,
}

impl Default for WorkbookSettings {
    fn default() -> Self {
        Self {
            display_preference: DisplayPreference::AsEntered,
            unit_preferences: UnitPreferences::default(),
            auto_recalculate: true,
            show_warnings: true,
        }
    }
}

/// A row or column insertion or deletion on one sheet.
///
/// Rows are 1-based; columns are letters (`"A"`, `"AB"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StructuralEdit {
    InsertRowBefore(usize),
    InsertRowAfter(usize),
    DeleteRow(usize),
    InsertColumnBefore(String),
    InsertColumnAfter(String),
    DeleteColumn(String),
}

/// What a structural edit does to one axis, normalised: an insertion before
/// a position, or a deletion at it (1-based).
enum AxisEdit {
    InsertBefore(usize),
    Delete(usize),
}

/// A workbook containing multiple sheets
#[derive(Debug)]
pub struct Workbook {
    /// Workbook name/title
    name: String,

    /// Sheets in the workbook
    sheets: Vec<Sheet>,

    /// Currently active sheet index
    active_sheet: usize,

    /// Workbook settings
    settings: WorkbookSettings,

    /// Named cell references (name -> (sheet_index, cell_address))
    named_ranges: HashMap<String, (usize, CellAddr)>,

    /// When the workbook's file was first created (RFC 3339), if it came
    /// from a file. Saving keeps it.
    created_at: Option<String>,

    /// Dirty flag (has unsaved changes)
    dirty: bool,

    /// Counts changes: every [`Workbook::mark_dirty`] adds one.
    revision: u64,

    /// What every formula on every sheet reads (cells, rectangles, named
    /// cells), keyed by (sheet index, cell).
    graph: DependencyGraph<SheetCell>,

    /// Formula cells whose dependencies could not be registered because
    /// they would close a cycle; recalculation gives them a
    /// circular-reference error.
    circular: HashSet<SheetCell>,

    /// Names (lower case) of sheets that formulas refer to but that do not
    /// exist, so adding such a sheet reconnects them.
    missing_sheets: HashSet<String>,

    /// Whether a sheet was handed out mutably since the graph was built, so
    /// the graph may not match the formulas. It is rebuilt before its next
    /// use.
    graph_stale: bool,
}

impl Workbook {
    /// Create a new workbook with a single sheet
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            sheets: vec![Sheet::with_name("Sheet1")],
            active_sheet: 0,
            settings: WorkbookSettings::default(),
            named_ranges: HashMap::new(),
            created_at: None,
            dirty: false,
            revision: 0,
            graph: DependencyGraph::new(),
            circular: HashSet::new(),
            missing_sheets: HashSet::new(),
            graph_stale: false,
        }
    }

    /// Get the workbook name
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Set the workbook name
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
        self.mark_dirty();
    }

    /// When the workbook's file was first created, if known (RFC 3339).
    pub fn created_at(&self) -> Option<&str> {
        self.created_at.as_deref()
    }

    /// Record when the workbook's file was first created. Metadata only:
    /// does not mark the workbook dirty.
    pub fn set_created_at(&mut self, created_at: Option<String>) {
        self.created_at = created_at;
    }

    /// Get the number of sheets
    pub fn sheet_count(&self) -> usize {
        self.sheets.len()
    }

    /// Get a sheet by index
    pub fn get_sheet(&self, index: usize) -> Option<&Sheet> {
        self.sheets.get(index)
    }

    /// Get a mutable reference to a sheet by index.
    ///
    /// Bypasses named-range maintenance, dependency registration and the
    /// dirty flag, and nothing is recalculated; prefer
    /// [`Workbook::set_cell`] and [`Workbook::apply_structural_edit`]. A
    /// caller that changes cells this way calls
    /// [`Workbook::recalculate_all`] afterwards (the workbook's dependency
    /// graph is rebuilt before its next use).
    pub fn get_sheet_mut(&mut self, index: usize) -> Option<&mut Sheet> {
        self.graph_stale = true;
        self.sheets.get_mut(index)
    }

    /// Get a sheet by name
    pub fn get_sheet_by_name(&self, name: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.name() == name)
    }

    /// Get a mutable reference to a sheet by name (same caveats as
    /// [`Workbook::get_sheet_mut`]).
    pub fn get_sheet_by_name_mut(&mut self, name: &str) -> Option<&mut Sheet> {
        self.graph_stale = true;
        self.sheets.iter_mut().find(|s| s.name() == name)
    }

    /// The index of the sheet a formula means by `name`: names are matched
    /// ignoring case, as in `Sheet2!A1` and `'my sheet'!A1`.
    pub fn sheet_index(&self, name: &str) -> Option<usize> {
        self.sheets
            .iter()
            .position(|sheet| sheet_names_match(sheet.name(), name))
    }

    /// Get the active sheet
    pub fn active_sheet(&self) -> &Sheet {
        &self.sheets[self.active_sheet]
    }

    /// Get a mutable reference to the active sheet (same caveats as
    /// [`Workbook::get_sheet_mut`]).
    pub fn active_sheet_mut(&mut self) -> &mut Sheet {
        self.graph_stale = true;
        &mut self.sheets[self.active_sheet]
    }

    /// Get the active sheet index
    pub fn active_sheet_index(&self) -> usize {
        self.active_sheet
    }

    /// Set the active sheet by index
    pub fn set_active_sheet(&mut self, index: usize) -> Result<(), WorkbookError> {
        if index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(index));
        }
        self.active_sheet = index;
        Ok(())
    }

    /// Whether `name` is already used by a sheet other than `except`.
    /// Sheet names are compared case-insensitively, as Excel does.
    pub fn is_sheet_name_taken(&self, name: &str, except: Option<usize>) -> bool {
        let wanted = name.to_lowercase();
        self.sheets
            .iter()
            .enumerate()
            .any(|(i, s)| Some(i) != except && s.name().to_lowercase() == wanted)
    }

    /// Add a new sheet with the first free default name (`SheetN`, counting
    /// up from the number of sheets plus one).
    pub fn add_sheet(&mut self) -> usize {
        let mut number = self.sheets.len() + 1;
        let name = loop {
            let candidate = format!("Sheet{}", number);
            if !self.is_sheet_name_taken(&candidate, None) {
                break candidate;
            }
            number += 1;
        };
        self.push_sheet(name)
    }

    /// Add a new sheet with a specific name.
    ///
    /// Fails with [`WorkbookError::SheetNameExists`] if another sheet has
    /// the same name, ignoring case.
    pub fn add_sheet_with_name(&mut self, name: impl Into<String>) -> Result<usize, WorkbookError> {
        let name = name.into();
        if self.is_sheet_name_taken(&name, None) {
            return Err(WorkbookError::SheetNameExists(name));
        }
        Ok(self.push_sheet(name))
    }

    /// Add a sheet. Formulas that already refer to its name (and showed
    /// `#REF!`) are connected to it and recalculated. (When the graph is
    /// stale, a sheet was changed directly and its caller recalculates.)
    fn push_sheet(&mut self, name: String) -> usize {
        let reconnect = !self.graph_stale && self.missing_sheets.contains(&name.to_lowercase());
        self.sheets.push(Sheet::with_name(name));
        if reconnect {
            self.rebuild_dependencies();
            self.recalculate_everything();
        }
        self.mark_dirty();
        self.sheets.len() - 1
    }

    /// Remove a sheet by index.
    ///
    /// References to the sheet in formulas on other sheets (`Gone!A1`)
    /// become `#REF!`. Named ranges on the removed sheet are deleted, names
    /// on later sheets are re-indexed, and every sheet is recalculated
    /// (formulas that used a deleted name now show an error).
    pub fn remove_sheet(&mut self, index: usize) -> Result<Sheet, WorkbookError> {
        if self.sheets.len() <= 1 {
            return Err(WorkbookError::CannotRemoveLastSheet);
        }

        if index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(index));
        }

        // Adjust active sheet if needed
        if self.active_sheet == index {
            self.active_sheet = index.saturating_sub(1);
        } else if self.active_sheet > index {
            self.active_sheet -= 1;
        }

        // References to the sheet become #REF! wherever they are.
        let name = self.sheets[index].name().to_string();
        for (i, sheet) in self.sheets.iter_mut().enumerate() {
            if i != index {
                sheet.rewrite_formulas(|expr| remove_sheet_in_expr(expr, &name), false);
            }
        }
        let removed = self.sheets.remove(index);

        self.named_ranges.retain(|_, (sheet, _)| *sheet != index);
        for (sheet, _) in self.named_ranges.values_mut() {
            if *sheet > index {
                *sheet -= 1;
            }
        }

        self.rebuild_dependencies();
        self.recalculate_all()?;
        self.mark_dirty();
        Ok(removed)
    }

    /// Rename a sheet.
    ///
    /// References to the sheet in every formula (`Old!A1`) are rewritten to
    /// the new name, quoted where the name needs it (`'New name'!A1`), and
    /// formulas that referred to the new name while no sheet had it now read
    /// this sheet. Every sheet is recalculated.
    ///
    /// Fails with [`WorkbookError::SheetNameExists`] if another sheet has
    /// the same name, ignoring case. A sheet may change the case of its own
    /// name.
    pub fn rename_sheet(
        &mut self,
        index: usize,
        new_name: impl Into<String>,
    ) -> Result<(), WorkbookError> {
        let new_name = new_name.into();

        if index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(index));
        }
        if self.is_sheet_name_taken(&new_name, Some(index)) {
            return Err(WorkbookError::SheetNameExists(new_name));
        }

        // Formulas that refer to the sheet by its old name follow it.
        let old_name = self.sheets[index].name().to_string();
        if old_name != new_name {
            for sheet in &mut self.sheets {
                sheet.rewrite_formulas(
                    |expr| rename_sheet_in_expr(expr, &old_name, &new_name),
                    false,
                );
            }
        }
        self.sheets[index].set_name(new_name);
        self.rebuild_dependencies();
        self.recalculate_all()?;
        self.mark_dirty();
        Ok(())
    }

    /// Get all sheet names
    pub fn sheet_names(&self) -> Vec<String> {
        self.sheets.iter().map(|s| s.name().to_string()).collect()
    }

    /// Get the workbook settings
    pub fn settings(&self) -> &WorkbookSettings {
        &self.settings
    }

    /// Get mutable workbook settings
    pub fn settings_mut(&mut self) -> &mut WorkbookSettings {
        self.mark_dirty();
        &mut self.settings
    }

    /// The display preference (As Entered, Metric, Imperial).
    pub fn display_preference(&self) -> DisplayPreference {
        self.settings.display_preference
    }

    /// Set the display preference. Marks the workbook dirty if it changes.
    pub fn set_display_preference(&mut self, pref: DisplayPreference) {
        if self.settings.display_preference != pref {
            self.settings.display_preference = pref;
            self.mark_dirty();
        }
    }

    /// The workbook's unit preferences.
    pub fn unit_preferences(&self) -> &UnitPreferences {
        &self.settings.unit_preferences
    }

    /// Replace the unit preferences, after checking every currency rate.
    /// Marks the workbook dirty if they change; on error nothing changes.
    ///
    /// Formulas convert currencies at these rates, so when the rates change
    /// every formula on every sheet is recalculated.
    pub fn set_unit_preferences(
        &mut self,
        preferences: UnitPreferences,
    ) -> Result<(), SettingsError> {
        preferences.validate()?;
        if self.settings.unit_preferences != preferences {
            let rates_changed =
                self.settings.unit_preferences.currency_rates != preferences.currency_rates;
            self.settings.unit_preferences = preferences;
            self.mark_dirty();
            if rates_changed {
                self.recalculate_everything();
            }
        }
        Ok(())
    }

    /// Replace the unit preferences without recalculating, for a loader
    /// that recalculates everything once it has read the whole file.
    /// Checks every rate as [`Workbook::set_unit_preferences`] does.
    pub(crate) fn restore_unit_preferences(
        &mut self,
        preferences: UnitPreferences,
    ) -> Result<(), SettingsError> {
        preferences.validate()?;
        self.settings.unit_preferences = preferences;
        Ok(())
    }

    /// Choose the metric system (see [`UnitPreferences::set_metric_system`]).
    /// Marks the workbook dirty.
    pub fn set_metric_system(&mut self, system: MetricSystem) {
        self.settings.unit_preferences.set_metric_system(system);
        self.mark_dirty();
    }

    /// Set one currency rate (units of `currency` per US dollar), used by
    /// display and by formulas alike. Marks the workbook dirty and
    /// recalculates every formula on every sheet; a rejected rate changes
    /// nothing.
    pub fn set_currency_rate(
        &mut self,
        currency: impl Into<String>,
        rate: f64,
    ) -> Result<(), SettingsError> {
        self.settings
            .unit_preferences
            .set_currency_rate(currency.into(), rate)?;
        self.mark_dirty();
        self.recalculate_everything();
        Ok(())
    }

    /// Check if the workbook has unsaved changes
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Mark the workbook as having unsaved changes. Also advances
    /// [`Workbook::revision`].
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.revision = self.revision.wrapping_add(1);
    }

    /// A counter that every change advances (every [`Workbook::mark_dirty`]).
    /// A saver records it before writing and clears the dirty flag only if
    /// it is unchanged afterwards, so an edit made during the write is not
    /// lost from the "unsaved changes" state. Not saved in files.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Mark the workbook dirty with a revision past `revision`. For a
    /// workbook that replaces another as the same document (undo restores
    /// an earlier state as a new `Workbook`): a save of the replaced one
    /// that finishes afterwards must not mark this one saved.
    pub fn mark_changed_after(&mut self, revision: u64) {
        self.dirty = true;
        self.revision = self.revision.max(revision).wrapping_add(1);
    }

    /// Mark the workbook as saved (no unsaved changes)
    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    // ------------------------------------------------------------------
    // Cells
    // ------------------------------------------------------------------

    /// Store a cell on a sheet and recalculate everything it affects.
    ///
    /// The formula's named references are registered as dependencies. If
    /// the write changes the value of a named cell, every sheet is
    /// recalculated, because formulas on other sheets can use the name.
    /// Marks the workbook dirty.
    pub fn set_cell(
        &mut self,
        sheet_index: usize,
        addr: CellAddr,
        cell: Cell,
    ) -> Result<(), WorkbookError> {
        self.write_cell(sheet_index, addr, cell, None)
    }

    /// Store a cell and give it a name (the inline `label: value` input).
    ///
    /// The name is validated first and registered only after the cell write
    /// succeeds, so a rejected formula leaves no name behind. A label that
    /// already names a different cell is an error
    /// ([`WorkbookError::NamedRangeExists`]); re-labelling the same cell is
    /// allowed.
    pub fn set_labeled_cell(
        &mut self,
        sheet_index: usize,
        addr: CellAddr,
        label: &str,
        cell: Cell,
    ) -> Result<(), WorkbookError> {
        if !Self::is_valid_name(label) {
            return Err(WorkbookError::InvalidName(label.to_string()));
        }
        if sheet_index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(sheet_index));
        }
        if let Some((existing_sheet, existing_addr)) = self.named_ranges.get(label) {
            if *existing_sheet != sheet_index || *existing_addr != addr {
                return Err(WorkbookError::NamedRangeExists(label.to_string()));
            }
        }

        // Register the formula as if the name already existed, so a formula
        // that reads its own label is caught as circular before anything
        // changes.
        let target = SheetCell::new(sheet_index, addr.clone());
        self.write_cell(sheet_index, addr.clone(), cell, Some((label, &target)))?;

        if self.named_ranges.get(label) != Some(&(sheet_index, addr.clone())) {
            let previous = self.named_ranges.clone();
            self.named_ranges
                .insert(label.to_string(), (sheet_index, addr));
            self.commit_name_change(previous, label)?;
        }
        Ok(())
    }

    /// Store a cell, register what its formula reads (with `label` naming a
    /// cell as if it were a named range already), and recalculate the cell
    /// and everything that depends on it, on every sheet.
    fn write_cell(
        &mut self,
        sheet_index: usize,
        addr: CellAddr,
        cell: Cell,
        label: Option<(&str, &SheetCell)>,
    ) -> Result<(), WorkbookError> {
        if sheet_index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(sheet_index));
        }
        self.ensure_graph();
        let node = SheetCell::new(sheet_index, addr.clone());
        match cell.formula() {
            Some(formula) => self.register_formula(&node, formula, label)?,
            None => self.graph.remove_dependencies(&node),
        }
        self.circular.remove(&node);

        // The sheet keeps its own graph of the references that stay on it.
        let mut mapping = self.get_named_range_mapping_for_sheet(sheet_index);
        if let Some((name, target)) = label {
            if target.sheet == sheet_index {
                mapping.insert(name.to_string(), target.addr.clone());
            }
        }
        if let Err(error) =
            self.sheets[sheet_index].set_with_named_ranges(addr, cell, Some(&mapping))
        {
            // The workbook accepted what the sheet refused, so they were out
            // of step: rebuild both from what is stored.
            self.graph_stale = true;
            return Err(error.into());
        }
        self.mark_dirty();
        self.recalculate_cells(&[node]);
        Ok(())
    }

    // ------------------------------------------------------------------
    // Structural edits
    // ------------------------------------------------------------------

    /// Insert or delete a row or column on a sheet.
    ///
    /// Moves the cells and rewrites formulas (as the `Sheet` methods do),
    /// and rewrites references to the edited sheet in formulas on every
    /// other sheet (`Data!A5`, `SUM(Data!A1:A9)`) the same way, leaving
    /// their unqualified references alone. Then moves every named range on
    /// that sheet with its cell. A name whose cell is deleted is removed;
    /// formulas that used it show an error afterwards. Every sheet is then
    /// recalculated and the workbook is marked dirty.
    ///
    /// Returns the names that were removed, sorted.
    pub fn apply_structural_edit(
        &mut self,
        sheet_index: usize,
        edit: StructuralEdit,
    ) -> Result<Vec<String>, WorkbookError> {
        if sheet_index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(sheet_index));
        }
        let invalid = WorkbookError::InvalidStructuralEdit;
        let column = |col: &str| column_to_number(col).map_err(|e| invalid(e.to_string()));
        let row = |row: usize| {
            if row == 0 {
                Err(invalid("rows are numbered from 1".to_string()))
            } else {
                Ok(row)
            }
        };

        // Normalise to (is_row, axis edit) before touching anything.
        let (is_row, axis) = match &edit {
            StructuralEdit::InsertRowBefore(r) => (true, AxisEdit::InsertBefore(row(*r)?)),
            StructuralEdit::InsertRowAfter(r) => (true, AxisEdit::InsertBefore(row(*r)? + 1)),
            StructuralEdit::DeleteRow(r) => (true, AxisEdit::Delete(row(*r)?)),
            StructuralEdit::InsertColumnBefore(c) => (false, AxisEdit::InsertBefore(column(c)?)),
            StructuralEdit::InsertColumnAfter(c) => (false, AxisEdit::InsertBefore(column(c)? + 1)),
            StructuralEdit::DeleteColumn(c) => (false, AxisEdit::Delete(column(c)?)),
        };

        let sheet = &mut self.sheets[sheet_index];
        match &edit {
            StructuralEdit::InsertRowBefore(r) => sheet.insert_row_before(*r),
            StructuralEdit::InsertRowAfter(r) => sheet.insert_row_after(*r),
            StructuralEdit::DeleteRow(r) => sheet.delete_row(*r),
            StructuralEdit::InsertColumnBefore(c) => sheet.insert_column_before(c),
            StructuralEdit::InsertColumnAfter(c) => sheet.insert_column_after(c),
            StructuralEdit::DeleteColumn(c) => sheet.delete_column(c),
        }
        .map_err(WorkbookError::InvalidStructuralEdit)?;
        self.mark_dirty();

        // References to the edited sheet from formulas on other sheets
        // (`Data!A5`) move with the cells; unqualified ones there do not.
        let name = self.sheets[sheet_index].name().to_string();
        let target = EditedSheet {
            name: &name,
            formula_is_on_it: false,
        };
        let rewrite = |expr: &Expr| match (is_row, &axis) {
            (true, AxisEdit::InsertBefore(at)) => shift_rows_on(expr, target, *at, 1),
            (true, AxisEdit::Delete(at)) => delete_row_on(expr, target, *at),
            (false, AxisEdit::InsertBefore(at)) => shift_columns_on(expr, target, *at, 1),
            (false, AxisEdit::Delete(at)) => delete_column_on(expr, target, *at),
        };
        for (index, sheet) in self.sheets.iter_mut().enumerate() {
            if index != sheet_index {
                sheet.rewrite_formulas(rewrite, false);
            }
        }

        let mut removed = Vec::new();
        let mut moved = Vec::new();
        for (name, (sheet, addr)) in &self.named_ranges {
            if *sheet != sheet_index {
                continue;
            }
            let position = if is_row {
                addr.row
            } else {
                column_to_number(&addr.col).map_err(|e| invalid(e.to_string()))?
            };
            let new_position = match axis {
                AxisEdit::InsertBefore(at) if position >= at => Some(position + 1),
                AxisEdit::Delete(at) if position == at => None,
                AxisEdit::Delete(at) if position > at => Some(position - 1),
                _ => Some(position),
            };
            match new_position {
                None => removed.push(name.clone()),
                Some(p) if p == position => {}
                Some(p) => {
                    let new_addr = if is_row {
                        CellAddr::new(addr.col.clone(), p)
                    } else {
                        CellAddr::new(
                            number_to_column(p).map_err(|e| invalid(e.to_string()))?,
                            addr.row,
                        )
                    };
                    moved.push((name.clone(), new_addr));
                }
            }
        }
        for name in &removed {
            self.named_ranges.remove(name);
        }
        for (name, new_addr) in moved {
            if let Some(entry) = self.named_ranges.get_mut(&name) {
                entry.1 = new_addr;
            }
        }
        removed.sort();

        self.rebuild_dependencies();
        self.recalculate_all()?;
        Ok(removed)
    }

    /// Insert a row before `row` (1-based). See [`Workbook::apply_structural_edit`].
    pub fn insert_row_before(
        &mut self,
        sheet_index: usize,
        row: usize,
    ) -> Result<Vec<String>, WorkbookError> {
        self.apply_structural_edit(sheet_index, StructuralEdit::InsertRowBefore(row))
    }

    /// Insert a row after `row` (1-based). See [`Workbook::apply_structural_edit`].
    pub fn insert_row_after(
        &mut self,
        sheet_index: usize,
        row: usize,
    ) -> Result<Vec<String>, WorkbookError> {
        self.apply_structural_edit(sheet_index, StructuralEdit::InsertRowAfter(row))
    }

    /// Delete row `row` (1-based). Names on that row are removed and
    /// returned. See [`Workbook::apply_structural_edit`].
    pub fn delete_row(
        &mut self,
        sheet_index: usize,
        row: usize,
    ) -> Result<Vec<String>, WorkbookError> {
        self.apply_structural_edit(sheet_index, StructuralEdit::DeleteRow(row))
    }

    /// Insert a column before `col`. See [`Workbook::apply_structural_edit`].
    pub fn insert_column_before(
        &mut self,
        sheet_index: usize,
        col: &str,
    ) -> Result<Vec<String>, WorkbookError> {
        self.apply_structural_edit(
            sheet_index,
            StructuralEdit::InsertColumnBefore(col.to_string()),
        )
    }

    /// Insert a column after `col`. See [`Workbook::apply_structural_edit`].
    pub fn insert_column_after(
        &mut self,
        sheet_index: usize,
        col: &str,
    ) -> Result<Vec<String>, WorkbookError> {
        self.apply_structural_edit(
            sheet_index,
            StructuralEdit::InsertColumnAfter(col.to_string()),
        )
    }

    /// Delete column `col`. Names in that column are removed and returned.
    /// See [`Workbook::apply_structural_edit`].
    pub fn delete_column(
        &mut self,
        sheet_index: usize,
        col: &str,
    ) -> Result<Vec<String>, WorkbookError> {
        self.apply_structural_edit(sheet_index, StructuralEdit::DeleteColumn(col.to_string()))
    }

    // ------------------------------------------------------------------
    // Named ranges
    // ------------------------------------------------------------------

    /// Create a named range. Fails with [`WorkbookError::NamedRangeExists`]
    /// if the name is taken, and with [`WorkbookError::CircularName`] if the
    /// name's cell has a formula that (through the name) reads itself.
    ///
    /// Formulas that already use the name start depending on it, and every
    /// sheet is recalculated.
    pub fn create_named_range(
        &mut self,
        name: impl Into<String>,
        sheet_index: usize,
        addr: CellAddr,
    ) -> Result<(), WorkbookError> {
        let name = name.into();
        self.validate_name_target(&name, sheet_index)?;
        if self.named_ranges.contains_key(&name) {
            return Err(WorkbookError::NamedRangeExists(name));
        }
        let previous = self.named_ranges.clone();
        self.named_ranges.insert(name.clone(), (sheet_index, addr));
        self.commit_name_change(previous, &name)
    }

    /// Add or overwrite a named range. Unlike
    /// [`Workbook::create_named_range`] an existing name is silently moved
    /// to the new cell; use this only where overwriting is intended.
    pub fn set_named_range(
        &mut self,
        name: impl Into<String>,
        sheet_index: usize,
        addr: CellAddr,
    ) -> Result<(), WorkbookError> {
        let name = name.into();
        self.validate_name_target(&name, sheet_index)?;
        let previous = self.named_ranges.clone();
        self.named_ranges.insert(name.clone(), (sheet_index, addr));
        self.commit_name_change(previous, &name)
    }

    /// Rename a named range, atomically: the new name is validated (and
    /// must not exist) before the old one is removed. Formulas are not
    /// rewritten; ones that use the old name show an error afterwards, and
    /// ones that already used the new name pick it up.
    pub fn rename_named_range(&mut self, old: &str, new: &str) -> Result<(), WorkbookError> {
        if !Self::is_valid_name(new) {
            return Err(WorkbookError::InvalidName(new.to_string()));
        }
        let Some(target) = self.named_ranges.get(old).cloned() else {
            return Err(WorkbookError::NamedRangeNotFound(old.to_string()));
        };
        if old == new {
            return Ok(());
        }
        if self.named_ranges.contains_key(new) {
            return Err(WorkbookError::NamedRangeExists(new.to_string()));
        }
        let previous = self.named_ranges.clone();
        self.named_ranges.remove(old);
        self.named_ranges.insert(new.to_string(), target);
        self.commit_name_change(previous, new)
    }

    /// Restore a named range while loading a file: validated like
    /// [`Workbook::create_named_range`], but dependencies are not
    /// re-registered and nothing is recalculated. A loader calls
    /// [`Workbook::rebuild_dependencies`] and [`Workbook::recalculate_all`]
    /// once every name is in place.
    pub fn restore_named_range(
        &mut self,
        name: &str,
        sheet_index: usize,
        addr: CellAddr,
    ) -> Result<(), WorkbookError> {
        self.validate_name_target(name, sheet_index)?;
        if self.named_ranges.contains_key(name) {
            return Err(WorkbookError::NamedRangeExists(name.to_string()));
        }
        self.named_ranges
            .insert(name.to_string(), (sheet_index, addr));
        Ok(())
    }

    /// Get a named range
    pub fn get_named_range(&self, name: &str) -> Option<(usize, &CellAddr)> {
        self.named_ranges.get(name).map(|(idx, addr)| (*idx, addr))
    }

    /// Remove a named range. Formulas that used it show an error afterwards.
    pub fn remove_named_range(&mut self, name: &str) -> Result<(), WorkbookError> {
        let previous = self.named_ranges.clone();
        if self.named_ranges.remove(name).is_none() {
            return Err(WorkbookError::NamedRangeNotFound(name.to_string()));
        }
        self.commit_name_change(previous, name)
    }

    /// List all named ranges
    pub fn list_named_ranges(&self) -> Vec<(String, usize, CellAddr)> {
        self.named_ranges
            .iter()
            .map(|(name, (sheet_idx, addr))| (name.clone(), *sheet_idx, addr.clone()))
            .collect()
    }

    /// Get the named range for a specific cell address on a sheet
    /// Returns the name if the cell has a named range, None otherwise
    pub fn get_named_range_for_cell(&self, sheet_index: usize, addr: &CellAddr) -> Option<String> {
        self.named_ranges
            .iter()
            .find(|(_, (sheet_idx, cell_addr))| *sheet_idx == sheet_index && cell_addr == addr)
            .map(|(name, _)| name.clone())
    }

    fn validate_name_target(&self, name: &str, sheet_index: usize) -> Result<(), WorkbookError> {
        if !Self::is_valid_name(name) {
            return Err(WorkbookError::InvalidName(name.to_string()));
        }
        if sheet_index >= self.sheets.len() {
            return Err(WorkbookError::InvalidSheetIndex(sheet_index));
        }
        Ok(())
    }

    /// After `named_ranges` changed: re-register dependencies, and either
    /// keep the change (recalculating everything) or, if it closed a cycle,
    /// restore `previous` and report the cycle.
    fn commit_name_change(
        &mut self,
        previous: HashMap<String, (usize, CellAddr)>,
        name: &str,
    ) -> Result<(), WorkbookError> {
        let circular_before = self.circular_cells();
        self.rebuild_dependencies();
        let new_cycle = self
            .circular_cells()
            .into_iter()
            .find(|cell| !circular_before.contains(cell));
        if let Some((sheet, cell)) = new_cycle {
            self.named_ranges = previous;
            self.rebuild_dependencies();
            self.recalculate_all()?;
            let sheet_name = self.sheets.get(sheet).map(Sheet::name).unwrap_or_default();
            return Err(WorkbookError::CircularName {
                name: name.to_string(),
                cell: format!("{}!{}", sheet_name, cell),
            });
        }
        self.recalculate_all()?;
        self.mark_dirty();
        Ok(())
    }

    fn circular_cells(&self) -> HashSet<(usize, CellAddr)> {
        self.circular
            .iter()
            .map(|node| (node.sheet, node.addr.clone()))
            .collect()
    }

    // ------------------------------------------------------------------
    // Dependencies and recalculation
    // ------------------------------------------------------------------

    /// Re-register the dependencies of every formula cell on every sheet:
    /// the cells and rectangles it reads on its own sheet and on other
    /// sheets, and the cells its names refer to.
    ///
    /// A formula that cannot be registered is kept, never dropped:
    /// - one that does not parse gets no dependencies (recalculation gives
    ///   it a `#NAME?` error);
    /// - one whose dependencies would close a cycle, on one sheet or across
    ///   sheets, gets none either and is marked circular, so recalculation
    ///   gives it a `#REF!` error rather than evaluating it.
    ///
    /// Sheets are registered in order, and each sheet's cells in address
    /// order, so in a cycle the cell registered last is the one marked.
    /// Each is returned as `(sheet index, cell, reason)`.
    pub fn rebuild_dependencies(&mut self) -> Vec<(usize, CellAddr, SheetError)> {
        self.graph = DependencyGraph::new();
        self.circular.clear();
        self.missing_sheets.clear();
        self.graph_stale = false;

        let mut problems = Vec::new();
        for index in 0..self.sheets.len() {
            // The sheet's own graph, for code that uses the sheet alone.
            let mapping = self.get_named_range_mapping_for_sheet(index);
            self.sheets[index].rebuild_dependencies_with_named_ranges(Some(&mapping));

            let mut formulas: Vec<(CellAddr, String)> = self.sheets[index]
                .formula_addresses()
                .into_iter()
                .filter_map(|addr| {
                    let formula = self.sheets[index].get(&addr)?.formula()?.to_string();
                    Some((addr, formula))
                })
                .collect();
            formulas.sort_by(|a, b| a.0.cmp(&b.0));
            for (addr, formula) in formulas {
                let node = SheetCell::new(index, addr.clone());
                if let Err(error) = self.register_formula(&node, &formula, None) {
                    if matches!(error, SheetError::CircularReference(_)) {
                        self.circular.insert(node);
                    }
                    problems.push((index, addr, error));
                }
            }
        }
        problems
    }

    /// Rebuild the dependency graph if a sheet was changed directly.
    fn ensure_graph(&mut self) {
        if self.graph_stale {
            self.rebuild_dependencies();
        }
    }

    /// Register what the formula of `node` reads, replacing what it read
    /// before. A formula that does not parse, or that would close a cycle,
    /// is refused and the graph is left as it was.
    fn register_formula(
        &mut self,
        node: &SheetCell,
        formula: &str,
        label: Option<(&str, &SheetCell)>,
    ) -> Result<(), SheetError> {
        let expr = parse_formula(formula).map_err(|e| SheetError::ParseError(e.to_string()))?;
        let (cells, ranges, missing) = self.resolve_references(node.sheet, &expr, label);

        let previous_cells = self.graph.get_dependencies(node);
        let previous_ranges = self.graph.get_sheet_range_dependencies(node);
        self.graph.remove_dependencies(node);
        self.add_dependencies(node, cells, ranges);

        if self.graph.has_circular_reference(node) {
            self.graph.remove_dependencies(node);
            self.add_dependencies(node, previous_cells, previous_ranges);
            return Err(SheetError::CircularReference(node.addr.to_string()));
        }
        self.missing_sheets.extend(missing);
        Ok(())
    }

    fn add_dependencies(
        &mut self,
        node: &SheetCell,
        cells: impl IntoIterator<Item = SheetCell>,
        ranges: impl IntoIterator<Item = (usize, CellRange)>,
    ) {
        for cell in cells {
            self.graph.add_dependency(node.clone(), cell);
        }
        for (sheet, range) in ranges {
            self.graph
                .add_sheet_range_dependency(node.clone(), sheet, range);
        }
    }

    /// The cells and rectangles a formula on sheet `sheet` reads, resolved
    /// to sheet indexes, and the (lower-case) names of sheets it refers to
    /// that do not exist. A single cell inside one of the formula's
    /// rectangles on the same sheet is left out, as already covered.
    #[allow(clippy::type_complexity)]
    fn resolve_references(
        &self,
        sheet: usize,
        expr: &Expr,
        label: Option<(&str, &SheetCell)>,
    ) -> (HashSet<SheetCell>, Vec<(usize, CellRange)>, Vec<String>) {
        let mut cells = HashSet::new();
        let mut ranges: Vec<(usize, CellRange)> = Vec::new();
        let mut missing = Vec::new();
        let mut on_sheet = |name: Option<&str>| match name {
            None => Some(sheet),
            Some(name) => {
                let found = self.sheet_index(name);
                if found.is_none() {
                    missing.push(name.to_lowercase());
                }
                found
            }
        };
        for reference in references(expr) {
            match reference {
                Reference::Cell { sheet, addr } => {
                    if let Some(index) = on_sheet(sheet) {
                        cells.insert(SheetCell::new(index, addr));
                    }
                }
                Reference::Range { sheet, range } => {
                    if let Some(index) = on_sheet(sheet) {
                        if !ranges.contains(&(index, range)) {
                            ranges.push((index, range));
                        }
                    }
                }
                Reference::Name(name) => {
                    let target = match label {
                        Some((label, target)) if label == name => Some(target.clone()),
                        _ => self
                            .named_ranges
                            .get(name)
                            .map(|(index, addr)| SheetCell::new(*index, addr.clone())),
                    };
                    cells.extend(target);
                }
            }
        }
        cells.retain(|cell| {
            !cell.addr.position().is_some_and(|(row, col)| {
                ranges
                    .iter()
                    .any(|(index, range)| *index == cell.sheet && range.contains_position(row, col))
            })
        });
        (cells, ranges, missing)
    }

    /// Recalculate every formula cell on every sheet, in dependency order
    /// across sheets, with the workbook's named ranges in scope. Does not
    /// mark the workbook dirty.
    pub fn recalculate_all(&mut self) -> Result<(), SheetError> {
        self.recalculate_everything();
        Ok(())
    }

    fn recalculate_everything(&mut self) {
        self.ensure_graph();
        let formulas: Vec<SheetCell> = (0..self.sheets.len())
            .flat_map(|index| {
                self.sheets[index]
                    .formula_addresses()
                    .into_iter()
                    .map(move |addr| SheetCell::new(index, addr))
            })
            .collect();
        self.recalculate_cells(&formulas);
    }

    /// Recalculate every formula cell of the active sheet, and everything on
    /// any sheet that depends on them, with the workbook's named ranges in
    /// scope.
    pub fn recalculate_active_sheet(&mut self) -> Result<(), SheetError> {
        self.ensure_graph();
        let index = self.active_sheet;
        let formulas: Vec<SheetCell> = self.sheets[index]
            .formula_addresses()
            .into_iter()
            .map(|addr| SheetCell::new(index, addr))
            .collect();
        self.recalculate_cells(&formulas);
        Ok(())
    }

    /// Recalculate the formula cells among `changed` and every formula that
    /// depends on them, on any sheet, each after everything it reads.
    fn recalculate_cells(&mut self, changed: &[SheetCell]) {
        for node in self.graph.calculation_order(changed) {
            let Some(formula) = self
                .sheets
                .get(node.sheet)
                .and_then(|sheet| sheet.get(&node.addr))
                .and_then(|cell| cell.formula())
                .map(str::to_string)
            else {
                continue;
            };
            let result = if self.circular.contains(&node) {
                Err(SheetError::CircularReference(node.addr.to_string()))
            } else {
                parse_formula(&formula)
                    .map_err(|e| SheetError::ParseError(e.to_string()))
                    .and_then(|expr| Ok(self.evaluate_expr(node.sheet, &expr)?))
            };
            self.sheets[node.sheet].store_result(&node.addr, result);
        }
    }

    /// Evaluate an expression as a formula cell on sheet `sheet_index`
    /// holding it would be evaluated: references to other sheets and named
    /// ranges read the cells' current values, and currencies convert at the
    /// workbook's rates (its unit preferences, as display does; a currency
    /// without one at the unit library's rate). Tools that need the engine's
    /// verdict on part of a formula (the Excel exporter asks for the unit of
    /// each operand) use this.
    pub fn evaluate_expr(&self, sheet_index: usize, expr: &Expr) -> Result<EvalResult, EvalError> {
        let Some(sheet) = self.sheets.get(sheet_index) else {
            return Err(EvalError::InvalidOperation(format!(
                "there is no sheet at index {}",
                sheet_index
            )));
        };
        let context = WorkbookContext {
            workbook: self,
            sheet: sheet_index,
        };
        Evaluator::with_context(sheet.library(), &context)
            .with_rates(&self.settings.unit_preferences)
            .eval(expr)
    }

    /// Resolve all named ranges to their current values
    /// Returns a HashMap mapping name to (value, unit)
    pub fn resolve_named_ranges(&self) -> HashMap<String, (f64, crate::core::units::Unit)> {
        let mut resolved = HashMap::new();

        for (name, (sheet_idx, addr)) in &self.named_ranges {
            if let Some(sheet) = self.get_sheet(*sheet_idx) {
                if let Some(cell) = sheet.get(addr) {
                    if let Some(value) = cell.as_number() {
                        resolved.insert(name.clone(), (value, cell.storage_unit().clone()));
                    }
                }
            }
        }

        resolved
    }

    /// Get named range mapping for a specific sheet (for dependency tracking)
    /// Returns a HashMap mapping name to cell address for ranges on this sheet
    pub fn get_named_range_mapping_for_sheet(
        &self,
        sheet_index: usize,
    ) -> HashMap<String, CellAddr> {
        self.named_ranges
            .iter()
            .filter(|(_, (sheet_idx, _))| *sheet_idx == sheet_index)
            .map(|(name, (_, addr))| (name.clone(), addr.clone()))
            .collect()
    }

    /// Whether `name` is a valid name for a named range: it starts with a
    /// lowercase letter or underscore and continues with ASCII letters,
    /// digits and underscores (the formula grammar's `named_ref`).
    pub fn is_valid_name(name: &str) -> bool {
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return false;
        };

        // Must start with lowercase letter or underscore
        if !first.is_ascii_lowercase() && first != '_' {
            return false;
        }

        // Rest must be alphanumeric or underscore
        chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    }
}

/// The evaluator's view of a workbook, from a formula on sheet `sheet`.
///
/// Unqualified references read that sheet; `Other!A1` and `Other!A1:B3`
/// read the sheet named `Other` (ignoring case); a name reads its cell's
/// current number. Nothing is recalculated here: the workbook evaluates
/// formulas in an order that respects references across sheets.
struct WorkbookContext<'a> {
    workbook: &'a Workbook,
    sheet: usize,
}

impl WorkbookContext<'_> {
    fn sheet(&self) -> &Sheet {
        &self.workbook.sheets[self.sheet]
    }

    fn named_sheet(&self, name: &str) -> Result<&Sheet, EvalError> {
        self.workbook
            .sheet_index(name)
            .map(|index| &self.workbook.sheets[index])
            .ok_or_else(|| EvalError::CellNotFound(format!("there is no sheet named '{}'", name)))
    }
}

impl EvalContext for WorkbookContext<'_> {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.sheet().content(addr))
    }

    fn cell_format(&self, addr: &CellAddr) -> NumberFormat {
        self.sheet().format_of(addr)
    }

    fn sheet_cell_format(&self, sheet: &str, addr: &CellAddr) -> NumberFormat {
        self.named_sheet(sheet)
            .map_or(NumberFormat::General, |sheet| sheet.format_of(addr))
    }

    fn range(&self, range: &CellRange) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        Ok(self.sheet().contents_in(range))
    }

    fn sheet_cell(&self, sheet: &str, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.named_sheet(sheet)?.content(addr))
    }

    fn sheet_range(
        &self,
        sheet: &str,
        range: &CellRange,
    ) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        Ok(self.named_sheet(sheet)?.contents_in(range))
    }

    /// A name reads its cell's number and unit, or its boolean; a name
    /// whose cell holds anything else (or does not exist) is not found, as
    /// before.
    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        self.workbook
            .named_ranges
            .get(name)
            .and_then(|(sheet, addr)| self.workbook.sheets.get(*sheet)?.get(addr))
            .and_then(|cell| match cell.as_bool() {
                Some(b) => Some(EvalResult::boolean(b)),
                None => cell.as_number().map(|value| {
                    EvalResult::new(value, cell.storage_unit().clone()).with_format(cell.format())
                }),
            })
            .ok_or_else(|| {
                EvalError::NamedRefNotFound(format!("Named reference '{}' not found", name))
            })
    }
}

impl Default for Workbook {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cell::Cell;
    use crate::core::table::CellAddr;
    use crate::core::units::{BaseDimension, Unit};

    #[test]
    fn test_workbook_creation() {
        let wb = Workbook::new("Test Workbook");
        assert_eq!(wb.name(), "Test Workbook");
        assert_eq!(wb.sheet_count(), 1);
        assert_eq!(wb.active_sheet().name(), "Sheet1");
        assert!(!wb.is_dirty());
    }

    #[test]
    fn test_add_sheets() {
        let mut wb = Workbook::new("Test");

        let idx1 = wb.add_sheet();
        assert_eq!(idx1, 1);
        assert_eq!(wb.sheet_count(), 2);

        let idx2 = wb.add_sheet_with_name("Custom").unwrap();
        assert_eq!(idx2, 2);
        assert_eq!(wb.get_sheet(2).unwrap().name(), "Custom");
        assert!(wb.is_dirty());
    }

    #[test]
    fn test_remove_sheet() {
        let mut wb = Workbook::new("Test");
        wb.add_sheet();
        wb.add_sheet();

        assert_eq!(wb.sheet_count(), 3);

        let removed = wb.remove_sheet(1).unwrap();
        assert_eq!(removed.name(), "Sheet2");
        assert_eq!(wb.sheet_count(), 2);
    }

    #[test]
    fn test_cannot_remove_last_sheet() {
        let mut wb = Workbook::new("Test");

        let result = wb.remove_sheet(0);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            WorkbookError::CannotRemoveLastSheet
        ));
    }

    #[test]
    fn test_rename_sheet() {
        let mut wb = Workbook::new("Test");
        wb.add_sheet();

        wb.rename_sheet(0, "First Sheet").unwrap();
        assert_eq!(wb.get_sheet(0).unwrap().name(), "First Sheet");

        wb.rename_sheet(1, "Second Sheet").unwrap();
        assert_eq!(wb.get_sheet(1).unwrap().name(), "Second Sheet");
    }

    #[test]
    fn test_duplicate_sheet_name() {
        let mut wb = Workbook::new("Test");
        wb.add_sheet();

        wb.rename_sheet(0, "MySheet").unwrap();

        let result = wb.rename_sheet(1, "MySheet");
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            WorkbookError::SheetNameExists(_)
        ));
    }

    #[test]
    fn test_active_sheet() {
        let mut wb = Workbook::new("Test");
        wb.add_sheet();
        wb.add_sheet();

        assert_eq!(wb.active_sheet_index(), 0);

        wb.set_active_sheet(2).unwrap();
        assert_eq!(wb.active_sheet_index(), 2);
        assert_eq!(wb.active_sheet().name(), "Sheet3");
    }

    #[test]
    fn test_get_sheet_by_name() {
        let mut wb = Workbook::new("Test");
        wb.add_sheet_with_name("MySheet").unwrap();

        let sheet = wb.get_sheet_by_name("MySheet");
        assert!(sheet.is_some());
        assert_eq!(sheet.unwrap().name(), "MySheet");

        let not_found = wb.get_sheet_by_name("NonExistent");
        assert!(not_found.is_none());
    }

    #[test]
    fn test_workbook_settings() {
        let mut wb = Workbook::new("Test");

        assert_eq!(
            wb.settings().display_preference,
            DisplayPreference::AsEntered
        );

        wb.set_display_preference(DisplayPreference::Metric);
        assert_eq!(wb.settings().display_preference, DisplayPreference::Metric);
        assert!(wb.is_dirty());
    }

    #[test]
    fn test_dirty_flag() {
        let mut wb = Workbook::new("Test");
        wb.mark_clean();
        assert!(!wb.is_dirty());

        wb.add_sheet();
        assert!(wb.is_dirty());

        wb.mark_clean();
        assert!(!wb.is_dirty());

        wb.set_name("New Name");
        assert!(wb.is_dirty());
    }

    #[test]
    fn every_change_advances_the_revision() {
        let mut wb = Workbook::new("Test");
        let start = wb.revision();
        wb.mark_clean();
        assert_eq!(wb.revision(), start, "marking clean is not a change");
        wb.add_sheet();
        let after_sheet = wb.revision();
        assert!(after_sheet > start);
        wb.set_cell(
            0,
            CellAddr::new("A", 1),
            Cell::new(1.0, Unit::dimensionless()),
        )
        .unwrap();
        assert!(wb.revision() > after_sheet);
    }

    #[test]
    fn preferences_belong_to_the_workbook() {
        let mut wb = Workbook::new("Test");
        wb.set_display_preference(DisplayPreference::AsEntered);
        assert!(!wb.is_dirty(), "setting the same mode is not a change");

        wb.set_metric_system(MetricSystem::CGS);
        assert!(wb.is_dirty());
        assert_eq!(wb.unit_preferences().metric_length, "cm");

        wb.mark_clean();
        assert!(wb.set_currency_rate("EUR", -1.0).is_err());
        assert!(!wb.is_dirty());
        wb.set_currency_rate("EUR", 0.5).unwrap();
        assert_eq!(wb.unit_preferences().currency_rate("EUR"), Some(0.5));

        let mut bad = wb.unit_preferences().clone();
        bad.currency_rates.insert("XYZ".into(), 0.0);
        assert!(wb.set_unit_preferences(bad).is_err());
        assert_eq!(wb.unit_preferences().currency_rate("XYZ"), None);
    }

    #[test]
    fn display_preference_names_round_trip() {
        for pref in [
            DisplayPreference::AsEntered,
            DisplayPreference::Metric,
            DisplayPreference::Imperial,
        ] {
            assert_eq!(DisplayPreference::from_name(pref.name()), Some(pref));
        }
        assert_eq!(DisplayPreference::from_name("metric"), None);
    }

    #[test]
    fn test_sheet_operations_in_workbook() {
        let mut wb = Workbook::new("Test");

        // Add a cell to the active sheet
        let addr = CellAddr::new("A", 1);
        let cell = Cell::new(42.0, Unit::simple("m", BaseDimension::Length));

        wb.active_sheet_mut().set(addr.clone(), cell).unwrap();

        // Retrieve the cell
        let retrieved = wb.active_sheet().get(&addr);
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().as_number(), Some(42.0));
    }

    #[test]
    fn test_set_named_range() {
        let mut wb = Workbook::new("Test");
        let addr = CellAddr::new("A", 1);

        // Set a named range
        wb.set_named_range("revenue", 0, addr.clone()).unwrap();

        // Retrieve it
        let result = wb.get_named_range("revenue");
        assert!(result.is_some());
        let (sheet_idx, cell_addr) = result.unwrap();
        assert_eq!(sheet_idx, 0);
        assert_eq!(cell_addr, &addr);
    }

    #[test]
    fn test_named_range_validation() {
        let mut wb = Workbook::new("Test");
        let addr = CellAddr::new("A", 1);

        // Valid names
        assert!(wb.set_named_range("revenue", 0, addr.clone()).is_ok());
        assert!(wb.set_named_range("tax_rate", 0, addr.clone()).is_ok());
        assert!(wb.set_named_range("_private", 0, addr.clone()).is_ok());
        assert!(wb.set_named_range("value123", 0, addr.clone()).is_ok());

        // Invalid names (uppercase, starts with number, etc.)
        assert!(wb.set_named_range("Revenue", 0, addr.clone()).is_err()); // Starts with uppercase
        assert!(wb.set_named_range("123value", 0, addr.clone()).is_err()); // Starts with number
        assert!(wb.set_named_range("my-value", 0, addr.clone()).is_err()); // Contains hyphen
        assert!(wb.set_named_range("", 0, addr.clone()).is_err()); // Empty
    }

    #[test]
    fn test_remove_named_range() {
        let mut wb = Workbook::new("Test");
        let addr = CellAddr::new("A", 1);

        wb.set_named_range("revenue", 0, addr).unwrap();
        assert!(wb.get_named_range("revenue").is_some());

        // Remove it
        wb.remove_named_range("revenue").unwrap();
        assert!(wb.get_named_range("revenue").is_none());

        // Removing non-existent range should error
        let result = wb.remove_named_range("nonexistent");
        assert!(result.is_err());
    }

    #[test]
    fn test_list_named_ranges() {
        let mut wb = Workbook::new("Test");

        wb.set_named_range("revenue", 0, CellAddr::new("A", 1))
            .unwrap();
        wb.set_named_range("cost", 0, CellAddr::new("A", 2))
            .unwrap();
        wb.set_named_range("profit", 0, CellAddr::new("A", 3))
            .unwrap();

        let ranges = wb.list_named_ranges();
        assert_eq!(ranges.len(), 3);

        // Check that all names are present
        let names: Vec<String> = ranges.iter().map(|(name, _, _)| name.clone()).collect();
        assert!(names.contains(&"revenue".to_string()));
        assert!(names.contains(&"cost".to_string()));
        assert!(names.contains(&"profit".to_string()));
    }

    #[test]
    fn test_named_range_invalid_sheet() {
        let mut wb = Workbook::new("Test");
        let addr = CellAddr::new("A", 1);

        // Try to set named range for non-existent sheet
        let result = wb.set_named_range("test", 999, addr);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            WorkbookError::InvalidSheetIndex(999)
        ));
    }

    #[test]
    fn test_named_range_dirty_flag() {
        let mut wb = Workbook::new("Test");
        wb.mark_clean();
        assert!(!wb.is_dirty());

        let addr = CellAddr::new("A", 1);
        wb.set_named_range("revenue", 0, addr).unwrap();
        assert!(wb.is_dirty());

        wb.mark_clean();
        wb.remove_named_range("revenue").unwrap();
        assert!(wb.is_dirty());
    }

    #[test]
    fn test_named_range_overwrite() {
        let mut wb = Workbook::new("Test");

        wb.set_named_range("value", 0, CellAddr::new("A", 1))
            .unwrap();

        let result = wb.get_named_range("value");
        assert_eq!(result.unwrap().1, &CellAddr::new("A", 1));

        // Overwrite with new address
        wb.set_named_range("value", 0, CellAddr::new("B", 2))
            .unwrap();

        let result = wb.get_named_range("value");
        assert_eq!(result.unwrap().1, &CellAddr::new("B", 2));
    }
}
