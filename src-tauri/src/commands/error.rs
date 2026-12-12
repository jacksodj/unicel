//! The error every Tauri command returns.
//!
//! # Wire format
//!
//! A failed command rejects with an object, never a bare string:
//!
//! ```json
//! { "kind": "name_exists", "message": "Named range already exists: price" }
//! ```
//!
//! - `kind` is one of a fixed set of snake_case names ([`ErrorKind`]); it is
//!   stable, so the UI can branch on it.
//! - `message` is the human text, the same text the commands returned as a
//!   plain string before this type existed.
//!
//! | kind | raised for |
//! | --- | --- |
//! | `no_workbook` | a command that needs a workbook ran before one was created or loaded |
//! | `invalid_address` | text that is not an A1 cell address or column |
//! | `invalid_input` | anything else the caller sent that cannot be used: a bad formula or label, an invalid name, a bad display mode, metric system or currency rate, deleting the last sheet, a bad row or column edit, a bad example file name, undo or redo with nothing to undo or redo |
//! | `circular_reference` | a formula or name that would refer to itself |
//! | `name_exists` | creating or renaming to a named range that exists |
//! | `name_not_found` | a named range that does not exist |
//! | `sheet_exists` | a sheet name already in use (ignoring case) |
//! | `sheet_not_found` | a sheet index or name that does not exist |
//! | `io` | reading or writing a file (or the clipboard) failed |
//! | `file_format` | a file that is not a readable `.usheet` (bad JSON, unsupported version) |
//! | `export` | the Excel export failed for a reason other than I/O |
//! | `internal` | a bug: the application state is unusable (a lock was poisoned by an earlier panic) or an invariant broke |

use crate::core::address::AddressError;
use crate::core::cell_input::CellInputError;
use crate::core::settings::SettingsError;
use crate::core::table::SheetError;
use crate::core::workbook::WorkbookError;
use crate::formats::excel::ExcelError;
use crate::formats::json::SerializationError;
use serde::Serialize;
use thiserror::Error;

/// The kind of a [`CommandError`]. Serialised as its snake_case name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    NoWorkbook,
    InvalidAddress,
    InvalidInput,
    CircularReference,
    NameExists,
    NameNotFound,
    SheetExists,
    SheetNotFound,
    Io,
    FileFormat,
    Export,
    Internal,
}

impl ErrorKind {
    /// Every kind, in declaration order.
    pub const ALL: [ErrorKind; 12] = [
        ErrorKind::NoWorkbook,
        ErrorKind::InvalidAddress,
        ErrorKind::InvalidInput,
        ErrorKind::CircularReference,
        ErrorKind::NameExists,
        ErrorKind::NameNotFound,
        ErrorKind::SheetExists,
        ErrorKind::SheetNotFound,
        ErrorKind::Io,
        ErrorKind::FileFormat,
        ErrorKind::Export,
        ErrorKind::Internal,
    ];
}

/// A command failure: a stable [`ErrorKind`] and the message to show.
/// Serialises as `{ "kind": "...", "message": "..." }` (see the module
/// documentation).
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[error("{message}")]
pub struct CommandError {
    pub kind: ErrorKind,
    pub message: String,
}

impl CommandError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /// No workbook has been created or loaded yet.
    pub fn no_workbook() -> Self {
        Self::new(ErrorKind::NoWorkbook, "No workbook loaded")
    }

    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidInput, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }
}

impl From<AddressError> for CommandError {
    fn from(error: AddressError) -> Self {
        Self::new(ErrorKind::InvalidAddress, error.to_string())
    }
}

fn sheet_error_kind(error: &SheetError) -> ErrorKind {
    match error {
        SheetError::InvalidCellRef(_) => ErrorKind::InvalidAddress,
        SheetError::CircularReference(_) => ErrorKind::CircularReference,
        SheetError::ParseError(_) | SheetError::EvalError(_) => ErrorKind::InvalidInput,
    }
}

impl From<SheetError> for CommandError {
    fn from(error: SheetError) -> Self {
        Self::new(sheet_error_kind(&error), error.to_string())
    }
}

impl From<WorkbookError> for CommandError {
    fn from(error: WorkbookError) -> Self {
        let kind = match &error {
            WorkbookError::SheetNotFound(_) | WorkbookError::InvalidSheetIndex(_) => {
                ErrorKind::SheetNotFound
            }
            WorkbookError::SheetNameExists(_) => ErrorKind::SheetExists,
            WorkbookError::NamedRangeExists(_) => ErrorKind::NameExists,
            WorkbookError::NamedRangeNotFound(_) => ErrorKind::NameNotFound,
            WorkbookError::CircularName { .. } => ErrorKind::CircularReference,
            WorkbookError::CannotRemoveLastSheet
            | WorkbookError::InvalidName(_)
            | WorkbookError::InvalidStructuralEdit(_) => ErrorKind::InvalidInput,
            // Transparent: the message is the sheet error's.
            WorkbookError::Sheet(inner) => sheet_error_kind(inner),
        };
        Self::new(kind, error.to_string())
    }
}

impl From<CellInputError> for CommandError {
    fn from(error: CellInputError) -> Self {
        Self::invalid_input(error.to_string())
    }
}

impl From<SettingsError> for CommandError {
    fn from(error: SettingsError) -> Self {
        Self::invalid_input(error.to_string())
    }
}

impl From<SerializationError> for CommandError {
    fn from(error: SerializationError) -> Self {
        let kind = match &error {
            SerializationError::IoError(_) => ErrorKind::Io,
            SerializationError::JsonError(_)
            | SerializationError::InvalidVersion { .. }
            | SerializationError::WorkbookError(_) => ErrorKind::FileFormat,
        };
        Self::new(kind, error.to_string())
    }
}

/// Excel export failures read "Failed to export to Excel: ...", as the
/// export command has always reported them.
impl From<ExcelError> for CommandError {
    fn from(error: ExcelError) -> Self {
        let kind = match &error {
            ExcelError::IoError(_)
            | ExcelError::XlsxError(rust_xlsxwriter::XlsxError::IoError(_)) => ErrorKind::Io,
            ExcelError::ExportFailed(_) | ExcelError::XlsxError(_) => ErrorKind::Export,
        };
        Self::new(kind, format!("Failed to export to Excel: {}", error))
    }
}

impl From<std::io::Error> for CommandError {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorKind::Io, error.to_string())
    }
}
