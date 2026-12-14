//! Unicel's application layer: the one open document and every operation a
//! shell offers on it. The Tauri app calls it through one-line command
//! wrappers; another shell (a test, a command-line tool, a future platform)
//! can call it directly.
//!
//! # The contract
//!
//! [`AppState`] is the application. It has one public method per operation
//! the frontend uses, named after its Tauri command (`create_workbook`,
//! `set_cell`, `undo`, ...; see `operations.rs`), taking and returning plain
//! data: the DTOs in this crate, a few engine types re-exported below, and
//! [`CommandError`] for every failure. Two lists need no document and are
//! free functions: [`list_units`] and [`example_workbooks`].
//!
//! What `AppState` promises:
//!
//! - **One lock for the document.** The workbook, its file, its load
//!   warnings and its undo history change together; a poisoned lock is an
//!   `internal` error, never a panic, and New or Open recovers it.
//! - **Undo for every change to content or structure.** Each such
//!   operation is one undo step; a failed one leaves nothing behind.
//! - **Revisions and the unsaved flag.** A save marks the workbook saved
//!   only if nothing changed it while the file was written.
//! - **Typed errors.** Every failure is a [`CommandError`] with a stable
//!   [`ErrorKind`]; its JSON form is in `error.rs`.
//! - **Display text from the engine.** Each [`CellData`] carries the text
//!   the grid shows and the text an editor starts with.
//!
//! The DTO field names and enum strings are fixed by
//! `src/api/dto-contract.json` (`tests/dto_contract.rs`).
//!
//! # What it must never depend on
//!
//! Tauri, dialogs, windows or any platform API, and `unicel-mcp`. A shell
//! adapts the platform to this crate (for example with
//! [`AppState::with_path_preparer`] and [`AppState::with_export_folder`]),
//! never the other way round. It depends on `unicel-core` only;
//! `src-tauri/tests/workspace.rs` fails if that changes.

mod bug_report;
mod catalog;
mod dto;
mod error;
mod export;
mod operations;
mod state;

pub use bug_report::bug_report;
pub use catalog::{example_workbooks, list_units, validate_example_filename};
pub use dto::{
    BugReportPayload, CellData, CellValueData, ExportedFile, HistoryState, NamedRangeInfo,
    WorkbookInfo,
};
pub use error::{CommandError, ErrorKind};
pub use export::excel_file_name;
pub use state::{AppState, ExportFolder, PreparePath};

/// Engine types that appear in this crate's operations and DTOs, so a
/// shell can name them without depending on `unicel-core` itself.
pub use unicel_core::{
    display::{UnitGroup, UnitOption, UnitSystem},
    formats::json::LoadWarning,
    settings::{MetricSystem, UnitPreferences},
    workbook::{DisplayPreference, Workbook},
};
