//! Sheets: cell storage, dependencies and recalculation.

pub mod dependency;
pub mod sheet;

pub use crate::core::address::CellAddr;
pub use dependency::DependencyGraph;
pub use sheet::{Sheet, SheetError};
