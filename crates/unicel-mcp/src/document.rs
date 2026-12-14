//! Loading, saving and recalculating the workbook the MCP server serves.
//!
//! The server holds its own copy of a workbook. It recalculates every sheet
//! once when it loads a file, as the desktop app does, and recalculates after
//! every write so formulas and their dependents never go stale.

use std::path::Path;
use unicel_core::formats::json::WorkbookFile;
use unicel_core::workbook::Workbook;

/// Load a `.usheet` file and recalculate every sheet.
///
/// The workbook is named after the file (its stem), as the desktop app
/// names a workbook it opens.
pub fn load_workbook(path: &Path) -> Result<Workbook, String> {
    let file = WorkbookFile::load_from_file(path)
        .map_err(|e| format!("Cannot load {}: {}", path.display(), e))?;
    let mut workbook = file
        .to_workbook()
        .map_err(|e| format!("Cannot read workbook in {}: {}", path.display(), e))?;
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        workbook.set_name(stem);
    }
    recalculate_all(&mut workbook)?;
    Ok(workbook)
}

/// Write the workbook to a `.usheet` file through the JSON format.
pub fn save_workbook(workbook: &Workbook, path: &Path) -> Result<(), String> {
    WorkbookFile::from_workbook(workbook)
        .save_to_file(path)
        .map_err(|e| format!("Cannot save to {}: {}", path.display(), e))
}

/// Recalculate after cells of one sheet were written. Formulas on any sheet
/// can read the written cells (`Sheet1!A1`, ranges, names), so the whole
/// workbook is recalculated, in dependency order across sheets.
pub fn recalculate_after_write(workbook: &mut Workbook, written: usize) -> Result<(), String> {
    if written >= workbook.sheet_count() {
        return Err(format!("No sheet at index {written}"));
    }
    recalculate_all(workbook)
}

/// Recalculate every sheet, in dependency order across sheets.
pub fn recalculate_all(workbook: &mut Workbook) -> Result<(), String> {
    workbook
        .recalculate_all()
        .map_err(|e| format!("Recalculation failed: {e}"))
}
