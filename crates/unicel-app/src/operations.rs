//! Every operation the application offers: one public method of
//! [`AppState`] each, named after the Tauri command that calls it.
//!
//! An operation reaches the document through `AppState`'s helpers (see
//! `state.rs` for the locking rules), calls the engine, and maps the result
//! to the DTOs the frontend reads (`dto.rs`). Every operation returns
//! `Result<_, CommandError>` (see `error.rs` for the wire format). Unit
//! parsing, cell-input parsing and display conversion live in the engine
//! (`unicel_core::units`, `cell_input`, `conversion` and `display`).
//!
//! Operations that read or change cells, structure or sizes take an
//! optional `sheet_index`: the sheet to act on. Without it they act on the
//! active sheet; an index past the last sheet is a `sheet_not_found`
//! error.
//!
//! Every public method here is a Tauri command (the shell's
//! `src/commands.rs` checks this), except [`AppState::debug_export`].

use crate::dto::{
    cell_to_data, cell_to_data_with_mode, cell_to_stored_data, unit_library, CellData,
    CellValueData, ExportedFile, HistoryState, NamedRangeInfo, WorkbookInfo,
};
use crate::error::{CommandError, ErrorKind};
use crate::export::excel_file_name;
use crate::state::{AppState, Direction};
use unicel_core::{
    address::{column_to_number, number_to_column},
    cell_input::{
        inherited_unit, parse_cell_entry, parse_cell_entry_inheriting,
        parse_cell_input as parse_label_input, CellInput,
    },
    conversion,
    formats::excel::{plan_export, write_plan, WriteOptions},
    formats::json::{LoadWarning, WorkbookFile},
    settings::{MetricSystem, UnitPreferences},
    table::{CellAddr, Sheet},
    workbook::{DisplayPreference, StructuralEdit, Workbook, WorkbookError},
};

/// The sheet a command acts on: `sheet_index` when given, otherwise the
/// active sheet. An index past the last sheet is `sheet_not_found`.
fn resolve_sheet(workbook: &Workbook, sheet_index: Option<usize>) -> Result<usize, CommandError> {
    match sheet_index {
        None => Ok(workbook.active_sheet_index()),
        Some(index) if index < workbook.sheet_count() => Ok(index),
        Some(index) => Err(WorkbookError::InvalidSheetIndex(index).into()),
    }
}

/// The sheet [`resolve_sheet`] chooses.
fn sheet_at(workbook: &Workbook, sheet_index: Option<usize>) -> Result<&Sheet, CommandError> {
    let index = resolve_sheet(workbook, sheet_index)?;
    workbook
        .get_sheet(index)
        .ok_or_else(|| WorkbookError::InvalidSheetIndex(index).into())
}

/// The sheet [`resolve_sheet`] chooses, mutably.
fn sheet_at_mut(
    workbook: &mut Workbook,
    sheet_index: Option<usize>,
) -> Result<&mut Sheet, CommandError> {
    let index = resolve_sheet(workbook, sheet_index)?;
    workbook
        .get_sheet_mut(index)
        .ok_or_else(|| WorkbookError::InvalidSheetIndex(index).into())
}

// Workbooks and cells

impl AppState {
    /// Make a new, empty workbook named `name` the open workbook (with an empty
    /// undo history).
    pub fn create_workbook(&self, name: String) -> Result<(), CommandError> {
        self.replace_workbook(Workbook::new(name), None, Vec::new());
        Ok(())
    }

    /// The open workbook's name, sheets, active sheet and unsaved-changes flag.
    pub fn get_workbook_info(&self) -> Result<WorkbookInfo, CommandError> {
        self.with_workbook(|workbook| {
            Ok(WorkbookInfo {
                name: workbook.name().to_string(),
                sheet_names: workbook.sheet_names(),
                active_sheet_index: workbook.active_sheet_index(),
                is_dirty: workbook.is_dirty(),
            })
        })
    }

    /// Every non-empty cell of a sheet (the active sheet when `sheet_index` is
    /// `None`), as shown under the workbook's display mode.
    pub fn get_sheet_cells(
        &self,
        sheet_index: Option<usize>,
    ) -> Result<Vec<(String, CellData)>, CommandError> {
        self.with_workbook(|workbook| {
            let display_mode = workbook.display_preference();
            let preferences = workbook.unit_preferences();

            tracing::debug!(
                "get_sheet_cells: display_mode={:?}, metric_time={}, imperial_time={}, \
                 time_rate_unit={}",
                display_mode,
                preferences.metric_time,
                preferences.imperial_time,
                preferences.time_rate_unit
            );

            let sheet = sheet_at(workbook, sheet_index)?;
            Ok(sheet
                .cell_addresses()
                .into_iter()
                .filter_map(|addr| {
                    sheet.get(&addr).map(|cell| {
                        (
                            addr.to_string(),
                            cell_to_data_with_mode(cell, display_mode, preferences),
                        )
                    })
                })
                .collect())
        })
    }

    /// Set a cell from what the user typed, on a sheet (the active sheet when
    /// `sheet_index` is `None`), as one undoable step. A bare number typed over
    /// a number with a unit keeps that unit
    /// (`unicel_core::cell_input::parse_cell_entry_inheriting`) unless
    /// `keep_unit` is `Some(false)`; then the text is read exactly as typed,
    /// as if the cell had been empty.
    pub fn set_cell(
        &self,
        sheet_index: Option<usize>,
        address: String,
        value: String,
        keep_unit: Option<bool>,
    ) -> Result<CellData, CommandError> {
        let keep_unit = keep_unit != Some(false);
        self.edit_workbook(
            |_| cell_edit_label(&address, &value),
            |workbook| set_cell_in(workbook, sheet_index, &address, &value, keep_unit),
        )
    }
}

/// The undo label of a cell edit: "Edit B3", or "Clear B3" for empty text.
fn cell_edit_label(address: &str, value: &str) -> String {
    let cell = CellAddr::from_string(address)
        .map(|addr| addr.to_string())
        .unwrap_or_else(|_| address.to_string());
    if value.trim().is_empty() {
        format!("Clear {}", cell)
    } else {
        format!("Edit {}", cell)
    }
}

fn set_cell_in(
    workbook: &mut Workbook,
    sheet_index: Option<usize>,
    address: &str,
    value: &str,
    keep_unit: bool,
) -> Result<CellData, CommandError> {
    let addr = CellAddr::from_string(address)?;
    let sheet_idx = resolve_sheet(workbook, sheet_index)?;

    // Parse input to check for inline label definition
    let parsed_input = parse_label_input(value)?;

    // The workbook registers dependencies (including named references),
    // recalculates what the change affects on every sheet and marks itself
    // dirty. A label is registered only once the cell write has succeeded.
    match parsed_input {
        CellInput::Plain(content) => {
            let previous_unit = keep_unit
                .then(|| workbook.get_sheet(sheet_idx)?.get(&addr))
                .flatten()
                .and_then(inherited_unit)
                .cloned();
            let cell =
                parse_cell_entry_inheriting(&content, previous_unit.as_ref(), unit_library())
                    .into_cell();
            workbook.set_cell(sheet_idx, addr.clone(), cell)
        }
        CellInput::Labeled { label, content, .. } => {
            let cell = parse_cell_entry(&content, unit_library()).into_cell();
            workbook.set_labeled_cell(sheet_idx, addr.clone(), &label, cell)
        }
    }?;

    // Return the updated cell (which may have been evaluated)
    let preferences = workbook.unit_preferences();
    let updated_cell = workbook
        .get_sheet(sheet_idx)
        .and_then(|sheet| sheet.get(&addr))
        .ok_or_else(|| CommandError::internal("Cell not found after setting"))?;

    Ok(cell_to_stored_data(updated_cell, Some(preferences)))
}

// Files

impl AppState {
    /// Save the open workbook as `.usheet`.
    ///
    /// The file contents are built under the lock; the lock is released for the
    /// disk write. The workbook is marked saved only if the write succeeded and
    /// nothing changed it in the meantime (its [`Workbook::revision`] is
    /// unchanged and it was not replaced).
    pub fn save_workbook(&self, path: String) -> Result<(), CommandError> {
        let (file, stamp) = self.snapshot(WorkbookFile::from_workbook)?;
        file.save_to_file(std::path::Path::new(&path))?;
        self.finish_save(stamp, path)
    }

    /// Load a `.usheet` file. Anything the file held that could not be loaded
    /// as written is kept as the load warnings (see
    /// [`AppState::get_load_warnings`]);
    /// the workbook itself loads clean. The workbook, its file path and the
    /// warnings are replaced together.
    ///
    /// The path goes through the shell's [`PreparePath`](crate::PreparePath)
    /// first: on iOS a file outside the app's sandbox (shared from another app,
    /// picked in Files, or bundled) is copied into the app's documents folder
    /// and that copy is opened; elsewhere the path is used as given.
    pub fn load_workbook(&self, path: String) -> Result<(), CommandError> {
        let path = self
            .prepare_path(std::path::Path::new(&path))?
            .to_string_lossy()
            .into_owned();
        let file = WorkbookFile::load_from_file(std::path::Path::new(&path))?;

        // Dependencies (named references included) are registered and every
        // sheet recalculated by the loader.
        let (mut workbook, warnings) = file.to_workbook_with_warnings()?;

        // Extract filename from path and set it as the workbook name
        if let Some(filename) = std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
        {
            workbook.set_name(filename);
        }
        // Naming the workbook after its file is not an unsaved change.
        workbook.mark_clean();

        for warning in &warnings {
            tracing::warn!("loading {}: {}", path, warning);
        }

        self.replace_workbook(workbook, Some(path.clone()), warnings);
        self.add_to_recent_files(path)
    }

    /// What the last load could not read as written: skipped cells and names,
    /// formulas kept with an error, renamed sheets, a newer format version.
    pub fn get_load_warnings(&self) -> Result<Vec<LoadWarning>, CommandError> {
        self.load_warnings()
    }

    /// The file the open workbook was loaded from or last saved to.
    pub fn get_current_file(&self) -> Result<Option<String>, CommandError> {
        self.current_file()
    }
}

// Display mode and unit preferences: both belong to the open workbook and
// are saved with it. Changing them marks the workbook dirty.

impl AppState {
    /// Set the workbook's display mode: `"AsEntered"`, `"Metric"` or
    /// `"Imperial"`.
    pub fn set_display_mode(&self, mode: String) -> Result<(), CommandError> {
        let display_mode = DisplayPreference::from_name(&mode).ok_or_else(|| {
            CommandError::invalid_input(format!("Invalid display mode: {}", mode))
        })?;

        tracing::info!("Setting display mode to: {:?}", display_mode);
        self.edit_workbook(
            |_| {
                let shown = match display_mode {
                    DisplayPreference::AsEntered => "As Entered",
                    DisplayPreference::Metric => "Metric",
                    DisplayPreference::Imperial => "Imperial",
                };
                format!("Switch display to {}", shown)
            },
            |workbook| {
                workbook.set_display_preference(display_mode);
                Ok(())
            },
        )
    }

    /// The workbook's display mode, as `set_display_mode` takes it.
    pub fn get_display_mode(&self) -> Result<String, CommandError> {
        self.with_workbook(|workbook| Ok(workbook.display_preference().name().to_string()))
    }

    pub fn get_unit_preferences(&self) -> Result<UnitPreferences, CommandError> {
        self.with_workbook(|workbook| Ok(workbook.unit_preferences().clone()))
    }

    /// Replace the unit preferences. If the currency rates change, every
    /// formula on every sheet is recalculated at the new rates.
    pub fn update_unit_preferences(
        &self,
        preferences: UnitPreferences,
    ) -> Result<(), CommandError> {
        tracing::info!(
            "update_unit_preferences called with: metric_time={}, imperial_time={}, \
             time_rate_unit={}",
            preferences.metric_time,
            preferences.imperial_time,
            preferences.time_rate_unit
        );
        self.edit_workbook(
            |_| "Change unit preferences".to_string(),
            |workbook| Ok(workbook.set_unit_preferences(preferences)?),
        )
    }

    /// Choose `"CGS"` or `"MKS"`; the metric length and mass preferences follow
    /// ([`UnitPreferences::set_metric_system`]).
    pub fn set_metric_system(&self, system: String) -> Result<(), CommandError> {
        let metric_system = MetricSystem::from_name(&system).ok_or_else(|| {
            CommandError::invalid_input(format!("Invalid metric system: {}", system))
        })?;
        self.edit_workbook(
            |_| format!("Use {} units", system),
            |workbook| {
                workbook.set_metric_system(metric_system);
                Ok(())
            },
        )
    }

    /// Set a currency rate (units of `currency` per US dollar). Display and
    /// formulas both convert at it, so every formula on every sheet is
    /// recalculated; undo restores the rate and the values in one step.
    pub fn set_currency_rate(&self, currency: String, rate: f64) -> Result<(), CommandError> {
        self.edit_workbook(
            |_| format!("Set {} rate", currency),
            |workbook| Ok(workbook.set_currency_rate(currency.clone(), rate)?),
        )
    }

    /// The currencies the workbook has rates for.
    pub fn get_currencies(&self) -> Result<Vec<String>, CommandError> {
        self.with_workbook(|workbook| Ok(workbook.unit_preferences().get_currencies()))
    }
}

// Units in use

impl AppState {
    /// Get all units currently in use in a sheet (the active sheet when
    /// `sheet_index` is `None`)
    pub fn get_units_in_use(
        &self,
        sheet_index: Option<usize>,
    ) -> Result<Vec<String>, CommandError> {
        use std::collections::HashSet;

        self.with_workbook(|workbook| {
            let sheet = sheet_at(workbook, sheet_index)?;
            let mut units = HashSet::new();

            for addr in sheet.cell_addresses() {
                if let Some(cell) = sheet.get(&addr) {
                    units.extend(conversion::unit_and_parts(cell.storage_unit().canonical()));
                }
            }

            let mut result: Vec<String> = units.into_iter().collect();
            result.sort();
            Ok(result)
        })
    }

    /// Get all base units currently in use in a sheet (the active sheet when
    /// `sheet_index` is `None`)
    pub fn get_base_units_in_use(
        &self,
        sheet_index: Option<usize>,
    ) -> Result<Vec<String>, CommandError> {
        use std::collections::HashSet;

        self.with_workbook(|workbook| {
            let sheet = sheet_at(workbook, sheet_index)?;
            let mut base_units = HashSet::new();

            for addr in sheet.cell_addresses() {
                if let Some(cell) = sheet.get(&addr) {
                    base_units.extend(cell.storage_unit().base_units());
                }
            }

            let mut result: Vec<String> = base_units.into_iter().collect();
            result.sort();
            Ok(result)
        })
    }

    /// Get all cell addresses of a sheet (the active sheet when `sheet_index`
    /// is `None`) that contain a specific base unit
    pub fn get_cells_with_base_unit(
        &self,
        sheet_index: Option<usize>,
        base_unit: String,
    ) -> Result<Vec<String>, CommandError> {
        self.with_workbook(|workbook| {
            let sheet = sheet_at(workbook, sheet_index)?;
            let mut matching_cells: Vec<String> = sheet
                .cell_addresses()
                .into_iter()
                .filter(|addr| {
                    sheet
                        .get(addr)
                        .is_some_and(|cell| cell.storage_unit().base_units().contains(&base_unit))
                })
                .map(|addr| addr.to_string())
                .collect();

            // Sort for consistent ordering
            matching_cells.sort();
            Ok(matching_cells)
        })
    }
}

// The debug export

impl AppState {
    /// Generate debug export text and copy to clipboard
    pub fn export_debug_to_clipboard(
        &self,
        sheet_index: Option<usize>,
        frontend_version: Option<String>,
        frontend_commit: Option<String>,
    ) -> Result<(), CommandError> {
        let debug_text = self.debug_export(sheet_index, frontend_version, frontend_commit)?;

        // Copy to clipboard using arboard
        use arboard::Clipboard;
        let clipboard_error = |message: String| CommandError::new(ErrorKind::Io, message);
        let mut clipboard = Clipboard::new()
            .map_err(|e| clipboard_error(format!("Failed to access clipboard: {}", e)))?;
        clipboard
            .set_text(debug_text)
            .map_err(|e| clipboard_error(format!("Failed to write to clipboard: {}", e)))?;

        Ok(())
    }

    /// The debug export text that [`AppState::export_debug_to_clipboard`]
    /// copies: versions, display settings and the cells of a sheet (the active
    /// sheet when `sheet_index` is `None`). Not a Tauri command; a shell that
    /// shows the text itself can call it.
    pub fn debug_export(
        &self,
        sheet_index: Option<usize>,
        frontend_version: Option<String>,
        frontend_commit: Option<String>,
    ) -> Result<String, CommandError> {
        self.with_workbook(|workbook| {
            let sheet = sheet_at(workbook, sheet_index)?;
            Ok(debug_text(
                workbook,
                sheet,
                frontend_version,
                frontend_commit,
            ))
        })
    }
}

fn debug_text(
    workbook: &Workbook,
    sheet: &Sheet,
    frontend_version: Option<String>,
    frontend_commit: Option<String>,
) -> String {
    let display_mode = workbook.display_preference();
    let preferences = workbook.unit_preferences();

    let mut output = String::new();

    // Version information
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    const GIT_COMMIT: &str = env!("GIT_COMMIT");

    // Backend version
    output.push_str(&format!(
        "version: backend={} commit={}\n",
        VERSION, GIT_COMMIT
    ));

    // Frontend version
    if let (Some(fe_version), Some(fe_commit)) = (frontend_version, frontend_commit) {
        output.push_str(&format!(
            "         frontend={} commit={}\n\n",
            fe_version, fe_commit
        ));
    } else {
        output.push_str("         frontend=unknown commit=unknown\n\n");
    }

    // Display mode
    output.push_str(&format!("display: {:?}\n", display_mode));

    // Unit settings
    output.push_str("\nunit settings:\n");
    output.push_str(&format!(
        "  metric system: {:?}\n",
        preferences.metric_system
    ));
    output.push_str(&format!("  metric length: {}\n", preferences.metric_length));
    output.push_str(&format!("  metric mass: {}\n", preferences.metric_mass));
    output.push_str(&format!("  metric time: {}\n", preferences.metric_time));
    output.push_str(&format!(
        "  imperial length: {}\n",
        preferences.imperial_length
    ));
    output.push_str(&format!("  imperial mass: {}\n", preferences.imperial_mass));
    output.push_str(&format!("  imperial time: {}\n", preferences.imperial_time));
    output.push_str(&format!(
        "  time rate unit: {}\n",
        preferences.time_rate_unit
    ));
    output.push_str(&format!("  currency: {}\n", preferences.currency));
    output.push_str(&format!(
        "  digital storage: {}\n",
        preferences.digital_storage_unit
    ));
    output.push_str(&format!(
        "  metric temperature: {}\n",
        preferences.metric_temperature
    ));
    output.push_str(&format!(
        "  imperial temperature: {}\n",
        preferences.imperial_temperature
    ));

    // Get all cells
    let mut cell_addresses: Vec<_> = sheet.cell_addresses();
    cell_addresses.sort_by(|a, b| {
        // Sort by row first, then column
        if a.row != b.row {
            a.row.cmp(&b.row)
        } else {
            a.col.cmp(&b.col)
        }
    });

    // Cells section
    output.push_str("\ncells:\n");
    for addr in cell_addresses {
        if let Some(cell) = sheet.get(&addr) {
            // Get storage value (unconverted)
            let storage_data = cell_to_data(cell);
            let storage_str = format_cell_value(&storage_data.value, &storage_data.storage_unit);

            // Get display value (converted based on mode)
            let display_data = cell_to_data_with_mode(cell, display_mode, preferences);
            let display_str = if let Some(display_unit) = &display_data.display_unit {
                format_cell_value(&display_data.value, display_unit)
            } else {
                storage_str.clone()
            };

            // Show formula if present
            if let Some(formula) = &storage_data.formula {
                output.push_str(&format!("{}: {} : {}\n", addr, formula, display_str));
            } else {
                output.push_str(&format!("{}: {} : {}\n", addr, storage_str, display_str));
            }
        }
    }

    output
}

/// Format cell value with unit for debug export
fn format_cell_value(value: &CellValueData, unit: &str) -> String {
    match value {
        CellValueData::Empty => String::new(),
        CellValueData::Number { value } => {
            // Special handling for percentages: convert 0.15 -> "15%"
            if unit == "%" {
                format!("{}%", value * 100.0)
            } else if unit.is_empty() || unit == "1" {
                format!("{}", value)
            } else {
                format!("{} {}", value, unit)
            }
        }
        CellValueData::Text { text } => text.clone(),
        CellValueData::Boolean { value } => unicel_core::cell::boolean_text(*value).to_string(),
        CellValueData::Error { message } => format!("#ERROR: {}", message),
    }
}

// Excel export and sheets

impl AppState {
    /// Export workbook to Excel format. The export plan is built under the
    /// lock; the file is written after it is released.
    pub fn export_to_excel(&self, path: String) -> Result<(), CommandError> {
        let plan = self.with_workbook(|workbook| Ok(plan_export(workbook)))?;
        write_plan(&plan, &path, WriteOptions::default())?;
        Ok(())
    }

    /// Export the workbook to Excel in the shell's export folder (see
    /// [`crate::ExportFolder`]; on iOS `Documents/Unicel/Exports`), named
    /// after the workbook ([`excel_file_name`]), and return where it went.
    /// The folder is created if needed; an earlier export of the same
    /// workbook is replaced. Where the shell has no export folder (the
    /// desktop, which exports through a save dialog with
    /// [`AppState::export_to_excel`]) this is `invalid_input`.
    pub fn export_to_excel_folder(&self) -> Result<ExportedFile, CommandError> {
        let folder = self.export_folder()?.ok_or_else(|| {
            CommandError::invalid_input(
                "This platform has no export folder; choose where to save the Excel file",
            )
        })?;
        let (plan, file_name) = self.with_workbook(|workbook| {
            Ok((plan_export(workbook), excel_file_name(workbook.name())))
        })?;
        std::fs::create_dir_all(&folder).map_err(|e| {
            CommandError::new(
                ErrorKind::Io,
                format!(
                    "Failed to create the export folder {}: {e}",
                    folder.display()
                ),
            )
        })?;
        let path = folder.join(&file_name);
        write_plan(&plan, &path, WriteOptions::default())?;
        Ok(ExportedFile {
            path: path.to_string_lossy().into_owned(),
            file_name,
        })
    }

    /// Set the active sheet by index. Not an undoable change.
    pub fn set_active_sheet(&self, index: usize) -> Result<(), CommandError> {
        self.with_workbook_mut(|workbook| {
            workbook.set_active_sheet(index)?;

            // Recalculate all formulas in the newly active sheet
            // This ensures all formula cells have up-to-date values
            workbook.recalculate_active_sheet()?;
            Ok(())
        })
    }

    /// Add a new sheet to the workbook
    pub fn add_sheet(&self) -> Result<usize, CommandError> {
        self.edit_workbook(
            |_| "Add sheet".to_string(),
            |workbook| Ok(workbook.add_sheet()),
        )
    }

    /// Rename a sheet
    pub fn rename_sheet(&self, index: usize, new_name: String) -> Result<(), CommandError> {
        self.edit_workbook(
            |workbook| match workbook.get_sheet(index) {
                Some(sheet) => format!("Rename sheet {} to {}", sheet.name(), new_name),
                None => format!("Rename sheet to {}", new_name),
            },
            |workbook| Ok(workbook.rename_sheet(index, new_name.clone())?),
        )
    }

    /// Delete a sheet (cannot delete last sheet)
    pub fn delete_sheet(&self, index: usize) -> Result<(), CommandError> {
        self.edit_workbook(
            |workbook| match workbook.get_sheet(index) {
                Some(sheet) => format!("Delete sheet {}", sheet.name()),
                None => "Delete sheet".to_string(),
            },
            |workbook| {
                workbook.remove_sheet(index)?;
                Ok(())
            },
        )
    }

    /// Check if a sheet has any data (non-empty cells)
    pub fn sheet_has_data(&self, index: usize) -> Result<bool, CommandError> {
        self.with_workbook(|workbook| {
            let sheet = workbook
                .get_sheet(index)
                .ok_or_else(|| CommandError::new(ErrorKind::SheetNotFound, "Sheet not found"))?;
            Ok(!sheet.cell_addresses().is_empty())
        })
    }
}

// Recent files (in memory; see `RecentFiles`)

impl AppState {
    /// Add a file to the recent files list
    fn add_to_recent_files(&self, path: String) -> Result<(), CommandError> {
        self.with_recent_files(|recent| recent.add(path))
    }

    /// Get the list of recent files, most recent first
    pub fn get_recent_files(&self) -> Result<Vec<String>, CommandError> {
        self.with_recent_files(|recent| recent.paths().to_vec())
    }
}

// Named ranges

impl AppState {
    /// List all named ranges in the workbook
    pub fn list_named_ranges(&self) -> Result<Vec<NamedRangeInfo>, CommandError> {
        self.with_workbook(|workbook| {
            Ok(workbook
                .list_named_ranges()
                .into_iter()
                .map(|(name, sheet_index, addr)| NamedRangeInfo {
                    name,
                    sheet_index,
                    cell_address: addr.to_string(),
                })
                .collect())
        })
    }

    /// Create a named range
    pub fn create_named_range(
        &self,
        name: String,
        sheet_index: usize,
        cell_address: String,
    ) -> Result<(), CommandError> {
        let addr = CellAddr::from_string(&cell_address)?;
        self.edit_workbook(
            |_| format!("Create name {}", name),
            |workbook| Ok(workbook.create_named_range(name.clone(), sheet_index, addr)?),
        )
    }

    /// Rename a named range. Fails if the new name is invalid or taken.
    pub fn rename_named_range(
        &self,
        old_name: String,
        new_name: String,
    ) -> Result<(), CommandError> {
        self.edit_workbook(
            |_| format!("Rename name {} to {}", old_name, new_name),
            |workbook| Ok(workbook.rename_named_range(&old_name, &new_name)?),
        )
    }

    /// Delete a named range
    pub fn delete_named_range(&self, name: String) -> Result<(), CommandError> {
        self.edit_workbook(
            |_| format!("Delete name {}", name),
            |workbook| Ok(workbook.remove_named_range(&name)?),
        )
    }

    /// Get information about a specific named range
    pub fn get_named_range(&self, name: String) -> Result<NamedRangeInfo, CommandError> {
        self.with_workbook(|workbook| {
            let (sheet_index, addr) = workbook
                .get_named_range(&name)
                .ok_or_else(|| WorkbookError::NamedRangeNotFound(name.clone()))?;
            Ok(NamedRangeInfo {
                cell_address: addr.to_string(),
                name,
                sheet_index,
            })
        })
    }

    /// Get the named range for a specific cell address
    /// Returns None if the cell doesn't have a named range
    pub fn get_named_range_for_cell(
        &self,
        sheet_index: usize,
        cell_address: String,
    ) -> Result<Option<String>, CommandError> {
        let addr = CellAddr::from_string(&cell_address)?;
        self.with_workbook(|workbook| Ok(workbook.get_named_range_for_cell(sheet_index, &addr)))
    }
}

// Column and row sizes. Each takes the sheet to act on; `None` is the
// active sheet.

impl AppState {
    /// Set the width of a column
    pub fn set_column_width(
        &self,
        sheet_index: Option<usize>,
        col: String,
        width: f64,
    ) -> Result<(), CommandError> {
        self.edit_workbook(
            |_| format!("Resize column {}", col),
            |workbook| {
                sheet_at_mut(workbook, sheet_index)?.set_column_width(col.clone(), width);
                workbook.mark_dirty();
                Ok(())
            },
        )
    }

    /// Get the width of a column
    pub fn get_column_width(
        &self,
        sheet_index: Option<usize>,
        col: String,
    ) -> Result<Option<f64>, CommandError> {
        self.with_workbook(|workbook| Ok(sheet_at(workbook, sheet_index)?.get_column_width(&col)))
    }

    /// Set the height of a row
    pub fn set_row_height(
        &self,
        sheet_index: Option<usize>,
        row: usize,
        height: f64,
    ) -> Result<(), CommandError> {
        self.edit_workbook(
            |_| format!("Resize row {}", row),
            |workbook| {
                sheet_at_mut(workbook, sheet_index)?.set_row_height(row, height);
                workbook.mark_dirty();
                Ok(())
            },
        )
    }

    /// Get the height of a row
    pub fn get_row_height(
        &self,
        sheet_index: Option<usize>,
        row: usize,
    ) -> Result<Option<f64>, CommandError> {
        self.with_workbook(|workbook| Ok(sheet_at(workbook, sheet_index)?.get_row_height(row)))
    }

    /// Get all custom column widths of a sheet
    pub fn get_all_column_widths(
        &self,
        sheet_index: Option<usize>,
    ) -> Result<std::collections::HashMap<String, f64>, CommandError> {
        self.with_workbook(|workbook| {
            Ok(sheet_at(workbook, sheet_index)?
                .get_all_column_widths()
                .clone())
        })
    }

    /// Get all custom row heights of a sheet
    pub fn get_all_row_heights(
        &self,
        sheet_index: Option<usize>,
    ) -> Result<std::collections::HashMap<usize, f64>, CommandError> {
        self.with_workbook(|workbook| {
            Ok(sheet_at(workbook, sheet_index)?
                .get_all_row_heights()
                .clone())
        })
    }
}

// Column and row insert/delete implementations, on a sheet (the active
// sheet when `sheet_index` is `None`)
//
// These go through `Workbook`, which moves named ranges with their cells
// (removing a name whose cell is deleted), recalculates every sheet and
// marks the workbook dirty.

impl AppState {
    fn structural_edit(
        &self,
        sheet_index: Option<usize>,
        edit: StructuralEdit,
    ) -> Result<(), CommandError> {
        let label = structural_edit_label(&edit);
        self.edit_workbook(
            |_| label,
            |workbook| {
                let sheet_index = resolve_sheet(workbook, sheet_index)?;
                let removed = workbook.apply_structural_edit(sheet_index, edit)?;
                if !removed.is_empty() {
                    tracing::info!("named ranges removed with their cells: {:?}", removed);
                }
                Ok(())
            },
        )
    }
}

/// The undo label of a row or column edit, naming the row or column the
/// edit inserts or deletes ("Insert row 5" for inserting after row 4).
fn structural_edit_label(edit: &StructuralEdit) -> String {
    let next_column = |col: &str| {
        column_to_number(col)
            .ok()
            .and_then(|n| number_to_column(n + 1).ok())
    };
    let column = |col: &str| col.to_uppercase();
    match edit {
        StructuralEdit::InsertRowBefore(row) => format!("Insert row {}", row),
        StructuralEdit::InsertRowAfter(row) => format!("Insert row {}", row.saturating_add(1)),
        StructuralEdit::DeleteRow(row) => format!("Delete row {}", row),
        StructuralEdit::InsertColumnBefore(col) => format!("Insert column {}", column(col)),
        StructuralEdit::InsertColumnAfter(col) => match next_column(col) {
            Some(next) => format!("Insert column {}", next),
            None => format!("Insert column after {}", column(col)),
        },
        StructuralEdit::DeleteColumn(col) => format!("Delete column {}", column(col)),
    }
}

impl AppState {
    pub fn insert_column_before(
        &self,
        sheet_index: Option<usize>,
        col: String,
    ) -> Result<(), CommandError> {
        self.structural_edit(sheet_index, StructuralEdit::InsertColumnBefore(col))
    }

    pub fn insert_column_after(
        &self,
        sheet_index: Option<usize>,
        col: String,
    ) -> Result<(), CommandError> {
        self.structural_edit(sheet_index, StructuralEdit::InsertColumnAfter(col))
    }

    pub fn insert_row_before(
        &self,
        sheet_index: Option<usize>,
        row: usize,
    ) -> Result<(), CommandError> {
        self.structural_edit(sheet_index, StructuralEdit::InsertRowBefore(row))
    }

    pub fn insert_row_after(
        &self,
        sheet_index: Option<usize>,
        row: usize,
    ) -> Result<(), CommandError> {
        self.structural_edit(sheet_index, StructuralEdit::InsertRowAfter(row))
    }

    pub fn delete_column(
        &self,
        sheet_index: Option<usize>,
        col: String,
    ) -> Result<(), CommandError> {
        self.structural_edit(sheet_index, StructuralEdit::DeleteColumn(col))
    }

    pub fn delete_row(&self, sheet_index: Option<usize>, row: usize) -> Result<(), CommandError> {
        self.structural_edit(sheet_index, StructuralEdit::DeleteRow(row))
    }
}

// Undo and redo (see `AppState::edit_workbook` for what is recorded)

impl AppState {
    /// Undo the latest change. Returns its label ("Edit B3"); `invalid_input`
    /// "Nothing to undo" if there is none. The workbook is rebuilt and
    /// recalculated as a load does, and marked unsaved.
    pub fn undo(&self) -> Result<String, CommandError> {
        self.step_history(Direction::Undo)
    }

    /// Redo the latest undone change. Returns its label; `invalid_input`
    /// "Nothing to redo" if there is none.
    pub fn redo(&self) -> Result<String, CommandError> {
        self.step_history(Direction::Redo)
    }

    /// Whether Undo and Redo can run, and the labels of what they would do.
    pub fn get_history_state(&self) -> Result<HistoryState, CommandError> {
        self.history_state()
    }
}
