//! The evaluator's view of the outside world.
//!
//! [`EvalContext`] is the only thing the formula engine knows about where
//! cell values come from. A sheet implements it for live evaluation; tests
//! and tools can implement it over a plain map; [`NoContext`] serves formulas
//! that contain literals only.

use super::value::{EvalError, EvalResult};
use crate::core::address::{CellAddr, CellRange};
use crate::core::units::Unit;

/// What a cell holds, as far as formula evaluation is concerned.
#[derive(Debug, Clone, PartialEq)]
pub enum CellContent {
    /// No cell has ever been stored at the address.
    Missing,
    /// The cell exists but has no value.
    Empty,
    /// A number with its storage unit.
    Number(f64, Unit),
    /// Text.
    Text(String),
    /// The cell's own formula failed; the message says why.
    Error(String),
}

impl CellContent {
    /// The numeric value and unit, when the cell holds a number.
    pub fn as_number(&self) -> Option<EvalResult> {
        match self {
            CellContent::Number(n, unit) => Some(EvalResult::new(*n, unit.clone())),
            _ => None,
        }
    }

    /// Whether the cell holds nothing (missing or empty).
    pub fn is_blank(&self) -> bool {
        matches!(self, CellContent::Missing | CellContent::Empty)
    }
}

/// Source of cell and name values for an evaluation.
///
/// # Contract
/// - `cell` must be pure for the lifetime of one evaluation: asking for the
///   same address twice returns the same content.
/// - `cell` returns stored values. It does not trigger recalculation; the
///   caller is responsible for evaluating cells in dependency order.
/// - `named` returns `Err(EvalError::NamedRefNotFound)` for unknown names.
pub trait EvalContext {
    /// Content of one cell.
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError>;

    /// Value of a named reference.
    fn named(&self, name: &str) -> Result<EvalResult, EvalError>;

    /// Content of every cell in a rectangle, in row-major order.
    ///
    /// The default asks `cell` for each address. Implementations backed by
    /// sparse storage may override it, provided the order and length match.
    fn range(&self, range: &CellRange) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        range
            .addresses()
            .map(|addr| {
                let content = self.cell(&addr)?;
                Ok((addr, content))
            })
            .collect()
    }
}

/// Context for formulas evaluated on their own, with no sheet behind them.
/// Every reference is an error.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoContext;

impl EvalContext for NoContext {
    fn cell(&self, _addr: &CellAddr) -> Result<CellContent, EvalError> {
        Err(EvalError::CellNotFound(
            "Cell references not supported in standalone evaluation".to_string(),
        ))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(format!(
            "Named reference '{}' not supported in standalone evaluation",
            name
        )))
    }
}
