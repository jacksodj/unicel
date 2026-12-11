// Workbook types and helper functions for Tauri commands
//
// Commands lock the application state, call `core`, and map the result to
// the DTOs the frontend reads. Unit parsing, cell-input parsing and display
// conversion live in `core::units`, `core::cell_input` and `core::conversion`.

use crate::core::{
    cell::{Cell, CellValue},
    cell_input::{parse_cell_entry, parse_cell_input as parse_label_input, CellInput},
    conversion::{self, format_unit},
    settings::UnitPreferences,
    table::CellAddr,
    units::UnitLibrary,
    workbook::{DisplayPreference, StructuralEdit, Workbook},
};
use crate::formats::json::{LoadWarning, WorkbookFile};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

/// Display mode for unit display
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum DisplayMode {
    AsEntered,
    Metric,
    Imperial,
}

/// Application state
pub struct AppState {
    pub workbook: Mutex<Option<Workbook>>,
    pub current_file: Mutex<Option<String>>,
    pub display_mode: Mutex<DisplayMode>,
    pub unit_preferences: Mutex<UnitPreferences>,
    pub recent_files: Mutex<Vec<String>>,
    /// What the last load could not read as written (empty after a clean
    /// load or a new workbook).
    pub load_warnings: Mutex<Vec<LoadWarning>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            workbook: Mutex::new(None),
            current_file: Mutex::new(None),
            display_mode: Mutex::new(DisplayMode::AsEntered),
            unit_preferences: Mutex::new(UnitPreferences::default()),
            recent_files: Mutex::new(Vec::new()),
            load_warnings: Mutex::new(Vec::new()),
        }
    }
}

/// Cell data for frontend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellData {
    pub value: CellValueData,
    pub storage_unit: String,
    pub display_unit: Option<String>,
    pub formula: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CellValueData {
    Empty,
    Number { value: f64 },
    Text { text: String },
    Error { message: String },
}

#[derive(Debug, Serialize)]
pub struct WorkbookInfo {
    pub name: String,
    pub sheet_names: Vec<String>,
    pub active_sheet_index: usize,
    pub is_dirty: bool,
}

// Helper functions: map core results to the DTOs above

/// The unit library used by every command. Building it is not free, so it is
/// built once.
fn unit_library() -> &'static UnitLibrary {
    static LIBRARY: OnceLock<UnitLibrary> = OnceLock::new();
    LIBRARY.get_or_init(UnitLibrary::new)
}

impl From<&DisplayMode> for DisplayPreference {
    fn from(mode: &DisplayMode) -> Self {
        match mode {
            DisplayMode::AsEntered => DisplayPreference::AsEntered,
            DisplayMode::Metric => DisplayPreference::Metric,
            DisplayMode::Imperial => DisplayPreference::Imperial,
        }
    }
}

fn value_to_data(value: &CellValue) -> CellValueData {
    match value {
        CellValue::Empty => CellValueData::Empty,
        CellValue::Number(n) => CellValueData::Number { value: *n },
        CellValue::Text(t) => CellValueData::Text { text: t.clone() },
        CellValue::Error(e) => CellValueData::Error { message: e.clone() },
    }
}

pub fn cell_to_data(cell: &Cell) -> CellData {
    let storage_unit = cell.storage_unit().canonical();
    let display_unit = cell.display_unit().canonical();

    CellData {
        value: value_to_data(cell.value()),
        storage_unit: format_unit(storage_unit),
        display_unit: (display_unit != storage_unit).then(|| format_unit(display_unit)),
        formula: cell.formula().map(|s| s.to_string()),
        warning: cell.warning().map(|s| s.to_string()),
    }
}

pub fn cell_to_data_with_mode(
    cell: &Cell,
    mode: &DisplayMode,
    preferences: &UnitPreferences,
) -> CellData {
    let storage_unit = cell.storage_unit().canonical();

    let shown = cell.as_number().and_then(|value| {
        conversion::display_value(
            value,
            storage_unit,
            mode.into(),
            preferences,
            unit_library(),
        )
    });
    tracing::debug!(
        "cell_to_data_with_mode: mode={:?}, storage_unit={:?} -> {:?}",
        mode,
        storage_unit,
        shown
    );

    let (value, display_unit) = match shown {
        Some(shown) => (
            CellValueData::Number { value: shown.value },
            Some(format_unit(&shown.unit)),
        ),
        None => (value_to_data(cell.value()), None),
    };

    CellData {
        value,
        storage_unit: format_unit(storage_unit),
        display_unit,
        formula: cell.formula().map(|s| s.to_string()),
        warning: cell.warning().map(|s| s.to_string()),
    }
}

// Workbook operations (library functions, not Tauri commands)

pub fn create_workbook_impl(state: &AppState, name: String) -> Result<(), String> {
    let workbook = Workbook::new(name);
    *state.workbook.lock().unwrap() = Some(workbook);
    *state.current_file.lock().unwrap() = None;
    state.load_warnings.lock().unwrap().clear();
    Ok(())
}

pub fn get_workbook_info_impl(state: &AppState) -> Result<WorkbookInfo, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    Ok(WorkbookInfo {
        name: workbook.name().to_string(),
        sheet_names: workbook.sheet_names(),
        active_sheet_index: workbook.active_sheet_index(),
        is_dirty: workbook.is_dirty(),
    })
}

pub fn get_sheet_cells_impl(state: &AppState) -> Result<Vec<(String, CellData)>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;
    let display_mode = state.display_mode.lock().unwrap().clone();
    let preferences = state.unit_preferences.lock().unwrap().clone();

    tracing::debug!("get_sheet_cells_impl: display_mode={:?}, metric_time={}, imperial_time={}, time_rate_unit={}",
        display_mode, preferences.metric_time, preferences.imperial_time, preferences.time_rate_unit);

    let sheet = workbook.active_sheet();
    let cells: Vec<(String, CellData)> = sheet
        .cell_addresses()
        .into_iter()
        .filter_map(|addr| {
            sheet.get(&addr).map(|cell| {
                (
                    addr.to_string(),
                    cell_to_data_with_mode(cell, &display_mode, &preferences),
                )
            })
        })
        .collect();

    Ok(cells)
}

pub fn set_cell_impl(state: &AppState, address: String, value: String) -> Result<CellData, String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    let addr = CellAddr::from_string(&address).map_err(|e| e.to_string())?;
    let active_sheet_idx = workbook.active_sheet_index();

    // Parse input to check for inline label definition
    let parsed_input = parse_label_input(&value).map_err(|e| e.to_string())?;

    // The workbook registers dependencies (including named references),
    // recalculates what the change affects on every sheet and marks itself
    // dirty. A label is registered only once the cell write has succeeded.
    match parsed_input {
        CellInput::Plain(content) => {
            let cell = parse_cell_entry(&content, unit_library()).into_cell();
            workbook.set_cell(active_sheet_idx, addr.clone(), cell)
        }
        CellInput::Labeled { label, content, .. } => {
            let cell = parse_cell_entry(&content, unit_library()).into_cell();
            workbook.set_labeled_cell(active_sheet_idx, addr.clone(), &label, cell)
        }
    }
    .map_err(|e| e.to_string())?;

    // Return the updated cell (which may have been evaluated)
    let updated_cell = workbook
        .active_sheet()
        .get(&addr)
        .ok_or("Cell not found after setting")?;

    Ok(cell_to_data(updated_cell))
}

pub fn save_workbook_impl(state: &AppState, path: String) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    let file = WorkbookFile::from_workbook(workbook);
    file.save_to_file(std::path::Path::new(&path))
        .map_err(|e| e.to_string())?;
    workbook.mark_clean();

    // Update current file path
    drop(workbook_guard);
    *state.current_file.lock().unwrap() = Some(path);

    Ok(())
}

/// Load a `.usheet` file. Anything the file held that could not be loaded
/// as written is kept in `AppState::load_warnings` (see
/// [`get_load_warnings_impl`]); the workbook itself loads clean.
pub fn load_workbook_impl(state: &AppState, path: String) -> Result<(), String> {
    let file =
        WorkbookFile::load_from_file(std::path::Path::new(&path)).map_err(|e| e.to_string())?;

    // Dependencies (named references included) are registered and every
    // sheet recalculated by the loader.
    let (mut workbook, warnings) = file
        .to_workbook_with_warnings()
        .map_err(|e| e.to_string())?;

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

    *state.workbook.lock().unwrap() = Some(workbook);
    *state.current_file.lock().unwrap() = Some(path.clone());
    *state.load_warnings.lock().unwrap() = warnings;

    // Add to recent files
    add_to_recent_files_impl(state, path);

    Ok(())
}

/// What the last load could not read as written: skipped cells and names,
/// formulas kept with an error, renamed sheets, a newer format version.
pub fn get_load_warnings_impl(state: &AppState) -> Vec<LoadWarning> {
    state.load_warnings.lock().unwrap().clone()
}

pub fn get_current_file_impl(state: &AppState) -> Option<String> {
    state.current_file.lock().unwrap().clone()
}

pub fn set_display_mode_impl(state: &AppState, mode: String) -> Result<(), String> {
    let display_mode = match mode.as_str() {
        "AsEntered" => DisplayMode::AsEntered,
        "Metric" => DisplayMode::Metric,
        "Imperial" => DisplayMode::Imperial,
        _ => return Err(format!("Invalid display mode: {}", mode)),
    };

    tracing::info!("Setting display mode to: {:?}", display_mode);
    *state.display_mode.lock().unwrap() = display_mode;
    Ok(())
}

// Unit preferences commands

pub fn get_unit_preferences_impl(state: &AppState) -> Result<UnitPreferences, String> {
    let prefs = state.unit_preferences.lock().unwrap();
    Ok(prefs.clone())
}

pub fn update_unit_preferences_impl(
    state: &AppState,
    preferences: UnitPreferences,
) -> Result<(), String> {
    tracing::info!("update_unit_preferences_impl called with: metric_time={}, imperial_time={}, time_rate_unit={}",
        preferences.metric_time, preferences.imperial_time, preferences.time_rate_unit);
    preferences.validate().map_err(|e| e.to_string())?;
    *state.unit_preferences.lock().unwrap() = preferences;
    tracing::info!("  preferences updated successfully");
    Ok(())
}

pub fn set_metric_system_impl(state: &AppState, system: String) -> Result<(), String> {
    use crate::core::settings::MetricSystem;

    let metric_system = match system.as_str() {
        "CGS" => MetricSystem::CGS,
        "MKS" => MetricSystem::MKS,
        _ => return Err(format!("Invalid metric system: {}", system)),
    };

    let mut prefs = state.unit_preferences.lock().unwrap();
    prefs.metric_system = metric_system;

    // Update default units based on system choice
    match prefs.metric_system {
        MetricSystem::CGS => {
            prefs.metric_length = "cm".to_string();
            prefs.metric_mass = "g".to_string();
        }
        MetricSystem::MKS => {
            prefs.metric_length = "m".to_string();
            prefs.metric_mass = "kg".to_string();
        }
    }

    Ok(())
}

pub fn set_currency_rate_impl(state: &AppState, currency: String, rate: f64) -> Result<(), String> {
    let mut prefs = state.unit_preferences.lock().unwrap();
    prefs
        .set_currency_rate(currency, rate)
        .map_err(|e| e.to_string())
}

pub fn get_currencies_impl(state: &AppState) -> Result<Vec<String>, String> {
    let prefs = state.unit_preferences.lock().unwrap();
    Ok(prefs.get_currencies())
}

/// Get all units currently in use in the active sheet
pub fn get_units_in_use_impl(state: &AppState) -> Result<Vec<String>, String> {
    use std::collections::HashSet;

    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    let sheet = workbook.active_sheet();
    let mut units = HashSet::new();

    for addr in sheet.cell_addresses() {
        if let Some(cell) = sheet.get(&addr) {
            units.extend(conversion::unit_and_parts(cell.storage_unit().canonical()));
        }
    }

    let mut result: Vec<String> = units.into_iter().collect();
    result.sort();
    Ok(result)
}

/// Get all base units currently in use in the active sheet
pub fn get_base_units_in_use_impl(state: &AppState) -> Result<Vec<String>, String> {
    use std::collections::HashSet;

    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;
    let sheet = workbook.active_sheet();
    let mut base_units = HashSet::new();

    for addr in sheet.cell_addresses() {
        if let Some(cell) = sheet.get(&addr) {
            let unit = cell.storage_unit();
            for base in unit.base_units() {
                base_units.insert(base);
            }
        }
    }

    let mut result: Vec<String> = base_units.into_iter().collect();
    result.sort();
    Ok(result)
}

/// Get all cell addresses that contain a specific base unit
pub fn get_cells_with_base_unit_impl(
    state: &AppState,
    base_unit: &str,
) -> Result<Vec<String>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;
    let sheet = workbook.active_sheet();
    let mut matching_cells = Vec::new();

    for addr in sheet.cell_addresses() {
        if let Some(cell) = sheet.get(&addr) {
            let unit = cell.storage_unit();
            let bases = unit.base_units();

            if bases.contains(&base_unit.to_string()) {
                matching_cells.push(addr.to_string());
            }
        }
    }

    // Sort for consistent ordering
    matching_cells.sort();
    Ok(matching_cells)
}

/// Generate debug export text and copy to clipboard
pub fn export_debug_to_clipboard_impl(
    state: &AppState,
    frontend_version: Option<String>,
    frontend_commit: Option<String>,
) -> Result<(), String> {
    let debug_text = get_debug_export_impl(state, frontend_version, frontend_commit)?;

    // Copy to clipboard using arboard
    use arboard::Clipboard;
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Failed to access clipboard: {}", e))?;
    clipboard
        .set_text(debug_text)
        .map_err(|e| format!("Failed to write to clipboard: {}", e))?;

    Ok(())
}

/// Generate debug export text for clipboard
pub fn get_debug_export_impl(
    state: &AppState,
    frontend_version: Option<String>,
    frontend_commit: Option<String>,
) -> Result<String, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;
    let display_mode = state.display_mode.lock().unwrap();
    let preferences = state.unit_preferences.lock().unwrap();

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
    let sheet = workbook.active_sheet();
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
            let display_data = cell_to_data_with_mode(cell, &display_mode, &preferences);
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

    Ok(output)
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
        CellValueData::Error { message } => format!("#ERROR: {}", message),
    }
}

/// Export workbook to Excel format
pub fn export_to_excel_impl(state: &AppState, path: String) -> Result<(), String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    // Use the export_to_excel function from formats module
    use crate::formats::export_to_excel;

    export_to_excel(workbook, &path).map_err(|e| format!("Failed to export to Excel: {}", e))?;

    Ok(())
}

/// Set the active sheet by index
pub fn set_active_sheet_impl(state: &AppState, index: usize) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook
        .set_active_sheet(index)
        .map_err(|e| e.to_string())?;

    // Recalculate all formulas in the newly active sheet
    // This ensures all formula cells have up-to-date values
    workbook
        .recalculate_active_sheet()
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Add a new sheet to the workbook
pub fn add_sheet_impl(state: &AppState) -> Result<usize, String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    let new_index = workbook.add_sheet();
    Ok(new_index)
}

/// Rename a sheet
pub fn rename_sheet_impl(state: &AppState, index: usize, new_name: String) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook
        .rename_sheet(index, new_name)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Delete a sheet (cannot delete last sheet)
pub fn delete_sheet_impl(state: &AppState, index: usize) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook.remove_sheet(index).map_err(|e| e.to_string())?;
    Ok(())
}

/// Check if a sheet has any data (non-empty cells)
pub fn sheet_has_data_impl(state: &AppState, index: usize) -> Result<bool, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    let sheet = workbook.get_sheet(index).ok_or("Sheet not found")?;
    let has_data = !sheet.cell_addresses().is_empty();

    Ok(has_data)
}

// Recent files management

/// Add a file to the recent files list
pub fn add_to_recent_files_impl(state: &AppState, path: String) {
    let mut recent_files = state.recent_files.lock().unwrap();

    // Remove the path if it already exists (we'll re-add it at the front)
    recent_files.retain(|p| p != &path);

    // Add to the front of the list
    recent_files.insert(0, path);

    // Keep only the 3 most recent files
    recent_files.truncate(3);
}

/// Get the list of recent files
pub fn get_recent_files_impl(state: &AppState) -> Vec<String> {
    state.recent_files.lock().unwrap().clone()
}

// Named range commands

/// Data structure for named range information
#[derive(Debug, Serialize, Deserialize)]
pub struct NamedRangeInfo {
    pub name: String,
    pub sheet_index: usize,
    pub cell_address: String,
}

/// List all named ranges in the workbook
pub fn list_named_ranges_impl(state: &AppState) -> Result<Vec<NamedRangeInfo>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    let ranges = workbook
        .list_named_ranges()
        .into_iter()
        .map(|(name, sheet_index, addr)| NamedRangeInfo {
            name,
            sheet_index,
            cell_address: addr.to_string(),
        })
        .collect();

    Ok(ranges)
}

/// Create a named range
pub fn create_named_range_impl(
    state: &AppState,
    name: String,
    sheet_index: usize,
    cell_address: String,
) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    let addr = CellAddr::from_string(&cell_address).map_err(|e| e.to_string())?;

    workbook
        .create_named_range(&name, sheet_index, addr)
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Rename a named range. Fails if the new name is invalid or taken.
pub fn rename_named_range_impl(
    state: &AppState,
    old_name: String,
    new_name: String,
) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook
        .rename_named_range(&old_name, &new_name)
        .map_err(|e| e.to_string())
}

/// Delete a named range
pub fn delete_named_range_impl(state: &AppState, name: String) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook
        .remove_named_range(&name)
        .map_err(|e| e.to_string())?;

    Ok(())
}

/// Get information about a specific named range
pub fn get_named_range_impl(state: &AppState, name: String) -> Result<NamedRangeInfo, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    let (sheet_index, addr) = workbook
        .get_named_range(&name)
        .ok_or_else(|| format!("Named range not found: {}", name))?;

    Ok(NamedRangeInfo {
        name,
        sheet_index,
        cell_address: addr.to_string(),
    })
}

/// Get the named range for a specific cell address
/// Returns None if the cell doesn't have a named range
pub fn get_named_range_for_cell_impl(
    state: &AppState,
    sheet_index: usize,
    cell_address: String,
) -> Result<Option<String>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    let addr = CellAddr::from_string(&cell_address).map_err(|e| e.to_string())?;

    Ok(workbook.get_named_range_for_cell(sheet_index, &addr))
}

// Column and row sizing commands

/// Set the width of a column
pub fn set_column_width_impl(state: &AppState, col: String, width: f64) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook.active_sheet_mut().set_column_width(col, width);
    workbook.mark_dirty();
    Ok(())
}

/// Get the width of a column
pub fn get_column_width_impl(state: &AppState, col: String) -> Result<Option<f64>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    Ok(workbook.active_sheet().get_column_width(&col))
}

/// Set the height of a row
pub fn set_row_height_impl(state: &AppState, row: usize, height: f64) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    workbook.active_sheet_mut().set_row_height(row, height);
    workbook.mark_dirty();
    Ok(())
}

/// Get the height of a row
pub fn get_row_height_impl(state: &AppState, row: usize) -> Result<Option<f64>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    Ok(workbook.active_sheet().get_row_height(row))
}

/// Get all custom column widths for the active sheet
pub fn get_all_column_widths_impl(
    state: &AppState,
) -> Result<std::collections::HashMap<String, f64>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    Ok(workbook.active_sheet().get_all_column_widths().clone())
}

/// Get all custom row heights for the active sheet
pub fn get_all_row_heights_impl(
    state: &AppState,
) -> Result<std::collections::HashMap<usize, f64>, String> {
    let workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_ref().ok_or("No workbook loaded")?;

    Ok(workbook.active_sheet().get_all_row_heights().clone())
}

// Column and row insert/delete implementations
//
// These go through `Workbook`, which moves named ranges with their cells
// (removing a name whose cell is deleted), recalculates every sheet and
// marks the workbook dirty.

fn structural_edit(state: &AppState, edit: StructuralEdit) -> Result<(), String> {
    let mut workbook_guard = state.workbook.lock().unwrap();
    let workbook = workbook_guard.as_mut().ok_or("No workbook loaded")?;

    let sheet_index = workbook.active_sheet_index();
    let removed = workbook
        .apply_structural_edit(sheet_index, edit)
        .map_err(|e| e.to_string())?;
    if !removed.is_empty() {
        tracing::info!("named ranges removed with their cells: {:?}", removed);
    }
    Ok(())
}

pub fn insert_column_before_impl(state: &AppState, col: String) -> Result<(), String> {
    structural_edit(state, StructuralEdit::InsertColumnBefore(col))
}

pub fn insert_column_after_impl(state: &AppState, col: String) -> Result<(), String> {
    structural_edit(state, StructuralEdit::InsertColumnAfter(col))
}

pub fn insert_row_before_impl(state: &AppState, row: usize) -> Result<(), String> {
    structural_edit(state, StructuralEdit::InsertRowBefore(row))
}

pub fn insert_row_after_impl(state: &AppState, row: usize) -> Result<(), String> {
    structural_edit(state, StructuralEdit::InsertRowAfter(row))
}

pub fn delete_column_impl(state: &AppState, col: String) -> Result<(), String> {
    structural_edit(state, StructuralEdit::DeleteColumn(col))
}

pub fn delete_row_impl(state: &AppState, row: usize) -> Result<(), String> {
    structural_edit(state, StructuralEdit::DeleteRow(row))
}

// Example workbooks

/// Check a file name asked for by `get_example_workbook_path`: a bare file
/// name, so a request cannot reach outside the examples folder.
pub fn validate_example_filename(filename: &str) -> Result<(), String> {
    let bare = !filename.is_empty()
        && !filename.contains('/')
        && !filename.contains('\\')
        && !filename.contains("..")
        && !filename.contains(':')
        && {
            let mut components = std::path::Path::new(filename).components();
            matches!(components.next(), Some(std::path::Component::Normal(_)))
                && components.next().is_none()
        };
    if bare {
        Ok(())
    } else {
        Err(format!("Invalid example file name: {}", filename))
    }
}
