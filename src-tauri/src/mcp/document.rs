//! Loading, saving and recalculating the workbook the MCP server serves.
//!
//! The server holds its own copy of a workbook. It recalculates every sheet
//! once when it loads a file, as the desktop app does, and recalculates after
//! every write so formulas and their dependents never go stale.

use crate::core::{table::CellAddr, workbook::Workbook};
use crate::formats::json::WorkbookFile;
use std::path::Path;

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

/// Recalculate every formula of one sheet, with the workbook's named ranges
/// in scope.
pub fn recalculate_sheet(workbook: &mut Workbook, index: usize) -> Result<(), String> {
    let named_refs = workbook.resolve_named_ranges();
    let sheet = workbook
        .get_sheet_mut(index)
        .ok_or_else(|| format!("No sheet at index {index}"))?;
    let formulas: Vec<CellAddr> = sheet
        .cell_addresses()
        .into_iter()
        .filter(|addr| sheet.get(addr).is_some_and(|cell| cell.formula().is_some()))
        .collect();
    if formulas.is_empty() {
        return Ok(());
    }
    sheet
        .recalculate_with_named_refs(&formulas, Some(&named_refs))
        .map_err(|e| format!("Recalculation failed: {e}"))
}

/// Recalculate after cells of one sheet were written: that sheet first, then
/// every other sheet, so formulas elsewhere that read a named cell on the
/// written sheet see its new value.
pub fn recalculate_after_write(workbook: &mut Workbook, written: usize) -> Result<(), String> {
    recalculate_sheet(workbook, written)?;
    for index in (0..workbook.sheet_count()).filter(|&i| i != written) {
        recalculate_sheet(workbook, index)?;
    }
    Ok(())
}

/// Recalculate every sheet, in workbook order.
pub fn recalculate_all(workbook: &mut Workbook) -> Result<(), String> {
    for index in 0..workbook.sheet_count() {
        recalculate_sheet(workbook, index)?;
    }
    Ok(())
}
