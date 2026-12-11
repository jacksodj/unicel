//! The evaluator's view of the outside world.
//!
//! [`EvalContext`] is the only thing the formula engine knows about where
//! cell values come from. A sheet implements it for live evaluation; tests
//! and tools can implement it over a plain map; [`NoContext`] serves formulas
//! that contain literals only.

use super::value::{EvalError, EvalResult, EvalValue};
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

    /// The cell as an evaluated value, when it holds a number or text.
    pub fn as_value(&self) -> Option<EvalResult> {
        match self {
            CellContent::Number(n, unit) => Some(EvalResult::new(*n, unit.clone())),
            CellContent::Text(text) => Some(EvalResult::text(text.clone())),
            _ => None,
        }
    }
}

impl From<EvalResult> for CellContent {
    fn from(result: EvalResult) -> Self {
        match result.value {
            EvalValue::Number(n) => CellContent::Number(n, result.unit),
            EvalValue::Text(text) => CellContent::Text(text),
        }
    }
}

/// A rectangle of cell contents, stored row by row. Lookup functions work on
/// grids; a single value is a 1 x 1 grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    width: usize,
    height: usize,
    cells: Vec<CellContent>,
}

impl Grid {
    /// Build a grid from row-major cells. `cells.len()` must be
    /// `width * height`; otherwise the grid is rejected.
    pub fn new(width: usize, height: usize, cells: Vec<CellContent>) -> Option<Self> {
        (width > 0 && cells.len() == width * height).then_some(Self {
            width,
            height,
            cells,
        })
    }

    /// A 1 x 1 grid holding one value.
    pub fn single(content: CellContent) -> Self {
        Self {
            width: 1,
            height: 1,
            cells: vec![content],
        }
    }

    /// Number of columns.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Number of rows.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Content at a 0-based row and column.
    pub fn get(&self, row: usize, col: usize) -> Option<&CellContent> {
        (row < self.height && col < self.width).then(|| &self.cells[row * self.width + col])
    }

    /// All cells in row-major order.
    pub fn cells(&self) -> &[CellContent] {
        &self.cells
    }

    /// One row, left to right.
    pub fn row(&self, row: usize) -> Vec<&CellContent> {
        (0..self.width)
            .filter_map(|col| self.get(row, col))
            .collect()
    }

    /// One column, top to bottom.
    pub fn column(&self, col: usize) -> Vec<&CellContent> {
        (0..self.height)
            .filter_map(|row| self.get(row, col))
            .collect()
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

    /// For a cell whose content is [`CellContent::Error`], the Excel code of
    /// that error (`#N/A`, `#DIV/0!`, ...) when the context knows it. A
    /// formula that refers to the cell then fails with the same kind of
    /// error, as in Excel. The default knows nothing.
    fn error_code(&self, _addr: &CellAddr) -> Option<String> {
        None
    }

    /// The current local date and time, for `TODAY()` and `NOW()`.
    ///
    /// The default reads the system clock. Tests override it to pin time.
    fn now(&self) -> chrono::NaiveDateTime {
        chrono::Local::now().naive_local()
    }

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
