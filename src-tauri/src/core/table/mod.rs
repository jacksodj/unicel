//! Sheets: cell storage, dependencies and recalculation.

pub mod dependency;
mod positions;
pub mod sheet;
mod store;

pub use crate::core::address::CellAddr;
pub use dependency::DependencyGraph;
pub use sheet::{Sheet, SheetError};
