//! Values produced by formula evaluation, and the errors it can raise.

use crate::core::units::Unit;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EvalError {
    #[error("Incompatible units: cannot {operation} {left} and {right}")]
    IncompatibleUnits {
        operation: String,
        left: String,
        right: String,
    },

    #[error("Division by zero")]
    DivisionByZero,

    #[error("Cell reference not found: {0}")]
    CellNotFound(String),

    #[error("Named reference not found: {0}")]
    NamedRefNotFound(String),

    #[error("Unknown unit: {0}")]
    UnknownUnit(String),

    #[error("Function not implemented: {0}")]
    FunctionNotImplemented(String),

    #[error("Invalid operation: {0}")]
    InvalidOperation(String),

    /// A lookup found nothing, or `NA()` was called (Excel's `#N/A`).
    #[error("Value not available: {0}")]
    NotAvailable(String),
}

impl EvalError {
    /// The Excel error code this error corresponds to.
    pub fn excel_code(&self) -> &'static str {
        match self {
            EvalError::DivisionByZero => "#DIV/0!",
            EvalError::CellNotFound(_) => "#REF!",
            EvalError::NamedRefNotFound(_) | EvalError::FunctionNotImplemented(_) => "#NAME?",
            EvalError::NotAvailable(_) => "#N/A",
            EvalError::IncompatibleUnits { .. }
            | EvalError::UnknownUnit(_)
            | EvalError::InvalidOperation(_) => "#VALUE!",
        }
    }

    /// The error a formula gets when it reads a cell that is in error.
    ///
    /// `text` is the cell's error as its context reports it
    /// ([`CellContent::Error`](super::context::CellContent)): when it
    /// begins with an Excel error code, the result has that same code, so
    /// `#N/A`, `#DIV/0!`, `#REF!` and `#NAME?` travel through formulas as
    /// they do in Excel. Anything else is `#VALUE!`.
    pub fn from_cell_error(text: &str) -> EvalError {
        let code = text.split([':', ' ']).next().unwrap_or_default();
        match code {
            "#N/A" => EvalError::NotAvailable(text.to_string()),
            "#DIV/0!" => EvalError::DivisionByZero,
            "#REF!" => EvalError::CellNotFound(text.to_string()),
            "#NAME?" => EvalError::NamedRefNotFound(text.to_string()),
            _ => EvalError::InvalidOperation(text.to_string()),
        }
    }

    /// Whether this is the "not available" error that `IFNA`/`ISNA` test for.
    pub fn is_not_available(&self) -> bool {
        matches!(self, EvalError::NotAvailable(_))
    }
}

/// Result of evaluating an expression
#[derive(Debug, Clone, PartialEq)]
pub struct EvalResult {
    /// The computed value (either number or text)
    pub value: EvalValue,

    /// The unit of the result (only applicable for numeric values)
    pub unit: Unit,

    /// Optional warning message (for incompatible but allowed operations)
    pub warning: Option<String>,
}

/// The value type for evaluation results
#[derive(Debug, Clone, PartialEq)]
pub enum EvalValue {
    Number(f64),
    Text(String),
}

impl EvalResult {
    pub fn new(value: f64, unit: Unit) -> Self {
        Self {
            value: EvalValue::Number(value),
            unit,
            warning: None,
        }
    }

    pub fn text(value: String) -> Self {
        Self {
            value: EvalValue::Text(value),
            unit: Unit::dimensionless(),
            warning: None,
        }
    }

    pub fn with_warning(mut self, warning: String) -> Self {
        self.warning = Some(warning);
        self
    }

    pub fn as_number(&self) -> Option<f64> {
        match self.value {
            EvalValue::Number(n) => Some(n),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match &self.value {
            EvalValue::Text(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_text(&self) -> bool {
        matches!(self.value, EvalValue::Text(_))
    }

    pub fn is_number(&self) -> bool {
        matches!(self.value, EvalValue::Number(_))
    }

    /// The numeric value, or an [`EvalError::InvalidOperation`] naming
    /// `operation` when the value is text. Engine code uses this rather than
    /// [`EvalResult::numeric_value`], which panics.
    pub fn require_number(&self, operation: &str) -> Result<f64, EvalError> {
        self.as_number().ok_or_else(|| {
            EvalError::InvalidOperation(format!("{} requires a number, got text", operation))
        })
    }

    /// Whether the value counts as true in a logical test (non-zero number).
    pub fn is_truthy(&self, operation: &str) -> Result<bool, EvalError> {
        Ok(self.require_number(operation)? != 0.0)
    }

    /// The value as display text: text as is, a bare number for a
    /// dimensionless value, `15%` for a percentage and `number unit`
    /// otherwise. Numbers are written to 15 significant digits, as Excel
    /// does, so `0.1 + 0.2` reads `0.3`.
    pub fn to_display_text(&self) -> String {
        match &self.value {
            EvalValue::Text(s) => s.clone(),
            EvalValue::Number(n) if self.unit.is_dimensionless() => display_number(*n),
            EvalValue::Number(n) if self.unit.canonical() == "%" => {
                format!("{}%", display_number(n * 100.0))
            }
            EvalValue::Number(n) => format!("{} {}", display_number(*n), self.unit),
        }
    }

    /// Build the dimensionless number that represents a boolean (1 or 0).
    pub fn boolean(value: bool) -> Self {
        Self::new(if value { 1.0 } else { 0.0 }, Unit::dimensionless())
    }

    /// Build a dimensionless number.
    pub fn scalar(value: f64) -> Self {
        Self::new(value, Unit::dimensionless())
    }

    /// Get the numeric value.
    ///
    /// # Panics
    /// Panics if the value is text. Call it only after checking
    /// [`EvalResult::is_number`]; otherwise use [`EvalResult::require_number`].
    pub fn numeric_value(&self) -> f64 {
        match self.value {
            EvalValue::Number(n) => n,
            EvalValue::Text(_) => panic!("Expected number, got text"),
        }
    }
}

/// A number as text, to 15 significant digits (binary noise such as
/// `0.30000000000000004` is not shown).
pub fn display_number(n: f64) -> String {
    if !n.is_finite() {
        return n.to_string();
    }
    // Round to 15 significant digits, then print the shortest text for that.
    format!("{:.14e}", n)
        .parse::<f64>()
        .map_or_else(|_| n.to_string(), |rounded| rounded.to_string())
}
