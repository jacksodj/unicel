//! The data the operations take and return: plain structs that serialise
//! to the JSON the frontend reads (`src/api/dtos.ts`), and the mapping from
//! the engine's cells to them.
//!
//! The field names and enum strings are a contract with the frontend:
//! `tests/dto_contract.rs` checks them against `src/api/dto-contract.json`,
//! which a Vitest test checks against the TypeScript types.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use unicel_core::{
    cell::{Cell, CellValue},
    conversion::{self, format_unit},
    display,
    settings::UnitPreferences,
    units::UnitLibrary,
    workbook::DisplayPreference,
};

/// A cell as the frontend shows and edits it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellData {
    pub value: CellValueData,
    pub storage_unit: String,
    pub display_unit: Option<String>,
    pub formula: Option<String>,
    pub warning: Option<String>,
    /// What the grid shows: the value in the unit shown, with that unit
    /// (`1,234.50 USD`, `15.00%`, `#ERROR: ...`); see `unicel_core::display`.
    #[serde(default)]
    pub display_text: String,
    /// What an editor starts with: the formula, or the stored value with
    /// its storage unit (`100 m`, `7%`); see `unicel_core::display`.
    #[serde(default)]
    pub edit_text: String,
}

/// A cell's value (`CellData::value`), tagged by `type`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CellValueData {
    Empty,
    Number {
        value: f64,
    },
    Text {
        text: String,
    },
    Error {
        message: String,
    },
    /// `TRUE` or `FALSE`.
    Boolean {
        value: bool,
    },
}

/// The open workbook at a glance (`get_workbook_info`).
#[derive(Debug, Serialize)]
pub struct WorkbookInfo {
    pub name: String,
    pub sheet_names: Vec<String>,
    pub active_sheet_index: usize,
    pub is_dirty: bool,
}

/// What Undo and Redo would do (`get_history_state`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
    /// The label of the step Undo would undo ("Edit B3").
    pub undo_label: Option<String>,
    /// The label of the step Redo would redo.
    pub redo_label: Option<String>,
}

/// The bug report e-mail (`prepare_bug_report`); see [`crate::bug_report`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BugReportPayload {
    /// The address to send the report to (the shell's
    /// `BUG_REPORT_ADDRESS`).
    pub recipient: String,
    pub subject: String,
    pub body: String,
}

/// An Excel file written to the platform's export folder
/// (`export_to_excel_folder`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportedFile {
    /// The full path of the file written.
    pub path: String,
    /// Its file name (`Budget.xlsx`), for telling the user where it is.
    pub file_name: String,
}

// Map engine cells to the DTOs above

/// The unit library used by every operation. Building it is not free, so it
/// is built once.
pub(crate) fn unit_library() -> &'static UnitLibrary {
    static LIBRARY: OnceLock<UnitLibrary> = OnceLock::new();
    LIBRARY.get_or_init(UnitLibrary::new)
}

fn value_to_data(value: &CellValue) -> CellValueData {
    match value {
        CellValue::Empty => CellValueData::Empty,
        CellValue::Number(n) => CellValueData::Number { value: *n },
        CellValue::Text(t) => CellValueData::Text { text: t.clone() },
        CellValue::Error(e) => CellValueData::Error { message: e.clone() },
        CellValue::Boolean(b) => CellValueData::Boolean { value: *b },
    }
}

/// A cell as stored. Its `display_text` is the stored value in the storage
/// unit.
pub(crate) fn cell_to_data(cell: &Cell) -> CellData {
    cell_to_stored_data(cell, None)
}

/// [`cell_to_data`], recognising the currencies `preferences` has rates for.
pub(crate) fn cell_to_stored_data(cell: &Cell, preferences: Option<&UnitPreferences>) -> CellData {
    let storage_unit = cell.storage_unit().canonical();
    let display_unit = cell.display_unit().canonical();

    CellData {
        value: value_to_data(cell.value()),
        storage_unit: format_unit(storage_unit),
        display_unit: (display_unit != storage_unit).then(|| format_unit(display_unit)),
        formula: cell.formula().map(|s| s.to_string()),
        warning: cell.warning().map(|s| s.to_string()),
        display_text: display::display_text(
            cell.value(),
            storage_unit,
            cell.format(),
            unit_library(),
            preferences,
        ),
        edit_text: display::edit_text(cell),
    }
}

/// A cell as shown under a display mode and unit preferences (normally the
/// workbook's own: `workbook.display_preference()`,
/// `workbook.unit_preferences()`).
pub(crate) fn cell_to_data_with_mode(
    cell: &Cell,
    mode: DisplayPreference,
    preferences: &UnitPreferences,
) -> CellData {
    let storage_unit = cell.storage_unit().canonical();

    let shown = cell.as_number().and_then(|value| {
        conversion::display_value(value, storage_unit, mode, preferences, unit_library())
    });
    tracing::debug!(
        "cell_to_data_with_mode: mode={:?}, storage_unit={:?} -> {:?}",
        mode,
        storage_unit,
        shown
    );

    let (value, display_unit, display_text) = match shown {
        Some(shown) => (
            CellValueData::Number { value: shown.value },
            Some(format_unit(&shown.unit)),
            display::display_text(
                &CellValue::Number(shown.value),
                &shown.unit,
                cell.format(),
                unit_library(),
                Some(preferences),
            ),
        ),
        None => (
            value_to_data(cell.value()),
            None,
            display::display_text(
                cell.value(),
                storage_unit,
                cell.format(),
                unit_library(),
                Some(preferences),
            ),
        ),
    };

    CellData {
        value,
        storage_unit: format_unit(storage_unit),
        display_unit,
        formula: cell.formula().map(|s| s.to_string()),
        warning: cell.warning().map(|s| s.to_string()),
        display_text,
        edit_text: display::edit_text(cell),
    }
}

/// A named range: a name for one cell (`list_named_ranges`, `get_named_range`).
#[derive(Debug, Serialize, Deserialize)]
pub struct NamedRangeInfo {
    pub name: String,
    pub sheet_index: usize,
    pub cell_address: String,
}
