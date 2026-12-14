//! One-way export of a workbook to Excel (.xlsx).
//!
//! Layout of the file:
//! - a "READ THIS FIRST" sheet;
//! - one sheet per Unicel sheet, with each Unicel column doubled: the value
//!   in column 2n-1 and its unit text in column 2n (Unicel `B3` is Excel
//!   `C3`);
//! - a `Conversions` sheet with the conversion factors formulas use, through
//!   the defined names `<name>_m` (multiplier) and `<name>_o` (offset);
//! - a "Unit Metadata" sheet with units, original formulas and notes.
//!
//! Every formula cell is written either as an Excel formula that recomputes
//! exactly the number Unicel shows (in the cell's storage unit), or as its
//! value with the reason on the metadata sheet. The export is split by
//! responsibility:
//! - [`translate`]: a Unicel formula AST to Excel formula text (pure);
//! - [`plain`]: evaluates Excel formula text with plain numbers, as Excel
//!   would, to check a translation;
//! - [`plan`]: the whole export as data ([`plan_export`]), checked;
//! - `writer`: the plan to an xlsx file.

pub(crate) mod conversions;
pub(crate) mod limits;
pub(crate) mod plain;
pub(crate) mod plan;
pub(crate) mod translate;
mod writer;

pub use conversions::ConversionEntry;
pub use plain::{evaluate_excel_formula, PlainError};
pub use plan::{plan_export, DefinedName, ExportPlan, ExportValue, PlannedCell, PlannedSheet};
pub use translate::{translate, TranslateContext, Translation};
pub use writer::{write_plan, write_plan_with_check, WriteOptions, CHECK_SHEET};

use crate::workbook::Workbook;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExcelError {
    #[error("Excel export failed: {0}")]
    ExportFailed(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Excel library error: {0}")]
    XlsxError(#[from] rust_xlsxwriter::XlsxError),
}

impl ExcelError {
    /// Whether the export failed reading or writing a file (as opposed to
    /// a workbook Excel cannot represent), whichever layer reported it.
    pub fn is_io(&self) -> bool {
        matches!(
            self,
            ExcelError::IoError(_) | ExcelError::XlsxError(rust_xlsxwriter::XlsxError::IoError(_))
        )
    }
}

/// Export a workbook to an Excel file: plan the export, then write it, with
/// Unicel's values as the formulas' cached results.
pub fn export_to_excel(workbook: &Workbook, path: impl AsRef<Path>) -> Result<(), ExcelError> {
    write_plan(&plan_export(workbook), path, WriteOptions::default())
}
