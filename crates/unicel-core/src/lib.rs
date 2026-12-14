//! Unicel's calculation engine: units, formulas, sheets and workbooks, and
//! the file formats that read and write them (`.usheet` load and save,
//! one-way Excel export).
//!
//! # What it promises
//!
//! - **Every value is a number with a unit.** Formulas do dimensional
//!   analysis; display conversion never changes what is stored.
//! - **No I/O outside [`formats`].** Only loading, saving and exporting
//!   touch the file system, and only the path they are given.
//! - **No panics on user input.** Bad input is a `Result::Err` or a cell
//!   error, never a panic.
//!
//! The contracts between the modules (`EvalContext`, `FormulaFunction` and
//! `FunctionSpec`, `Arithmetic`, the Excel fidelity invariant) are written
//! out in `docs/ARCHITECTURE.md`.
//!
//! # What it must never depend on
//!
//! Tauri or any other UI toolkit, dialogs, the clipboard, platform code, or
//! another Unicel crate. Everything else depends on this crate, never the
//! other way round; `src-tauri/tests/workspace.rs` fails if that changes.
//!
//! # Layout
//!
//! Inside the engine, dependencies run one way:
//!
//! ```text
//! workbook ─▶ table ─▶ formula ─▶ units
//!                 └──▶ cell ────▶ units
//! address  (used by table, formula and formats)
//! ```
//!
//! `formula` does not depend on `table`: it reads cells only through
//! [`formula::EvalContext`].

pub mod address;
pub mod cell;
pub mod cell_input;
pub mod conversion;
pub mod display;
pub mod formats;
pub mod formula;
pub mod history;
pub mod settings;
pub mod table;
pub mod units;
pub(crate) mod value_format;
pub mod workbook;

pub use cell::{Cell, CellValue};
pub use units::Unit;
pub use workbook::Workbook;
