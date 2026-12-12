//! Values produced by formula evaluation, and the errors it can raise.

use crate::core::units::Unit;
pub use crate::core::value_format::NumberFormat;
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

    /// How the number is shown: General, or a date or time for a serial
    /// that a date function returned or that came from a date cell (see
    /// [`NumberFormat`]). Only meaningful for numbers.
    pub format: NumberFormat,
}

/// The value type for evaluation results
#[derive(Debug, Clone, PartialEq)]
pub enum EvalValue {
    Number(f64),
    Text(String),
    /// A logical value, as Excel's `TRUE` and `FALSE`. It has no unit. In
    /// arithmetic it reads as 1 or 0 ([`EvalResult::require_number`]); it
    /// is not a number for `ISNUMBER`, and aggregates skip it in a range.
    Boolean(bool),
}

impl EvalResult {
    pub fn new(value: f64, unit: Unit) -> Self {
        Self {
            value: EvalValue::Number(value),
            unit,
            warning: None,
            format: NumberFormat::General,
        }
    }

    pub fn text(value: String) -> Self {
        Self {
            value: EvalValue::Text(value),
            unit: Unit::dimensionless(),
            warning: None,
            format: NumberFormat::General,
        }
    }

    /// The same value shown with `format` (for a number; anything else
    /// keeps General).
    pub fn with_format(mut self, format: NumberFormat) -> Self {
        self.format = if self.is_number() {
            format
        } else {
            NumberFormat::General
        };
        self
    }

    pub fn with_warning(mut self, warning: String) -> Self {
        self.warning = Some(warning);
        self
    }

    /// The number, when the value is a number. A boolean is not a number
    /// here (use [`EvalResult::require_number`] to read it as 1 or 0).
    pub fn as_number(&self) -> Option<f64> {
        match self.value {
            EvalValue::Number(n) => Some(n),
            _ => None,
        }
    }

    /// The logical value, when the value is a boolean.
    pub fn as_bool(&self) -> Option<bool> {
        match self.value {
            EvalValue::Boolean(b) => Some(b),
            _ => None,
        }
    }

    /// Whether the value is a boolean (`TRUE` or `FALSE`).
    pub fn is_boolean(&self) -> bool {
        matches!(self.value, EvalValue::Boolean(_))
    }

    /// The value as a number where Excel coerces one: a number as it is, a
    /// boolean as 1 or 0. `None` for text.
    pub fn as_numeric(&self) -> Option<f64> {
        match self.value {
            EvalValue::Number(n) => Some(n),
            EvalValue::Boolean(b) => Some(if b { 1.0 } else { 0.0 }),
            EvalValue::Text(_) => None,
        }
    }

    /// The value with a boolean turned into the dimensionless number 1 or
    /// 0, as Excel reads a logical value given directly to a function that
    /// wants a number. Numbers and text are returned unchanged.
    pub fn into_numeric(self) -> Self {
        match self.value {
            EvalValue::Boolean(b) => Self::scalar(if b { 1.0 } else { 0.0 }),
            _ => self,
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

    /// The numeric value (a boolean reads as 1 or 0, as in Excel), or an
    /// [`EvalError::InvalidOperation`] naming `operation` when the value is
    /// text. Engine code uses this rather than
    /// [`EvalResult::numeric_value`], which panics.
    pub fn require_number(&self, operation: &str) -> Result<f64, EvalError> {
        self.as_numeric().ok_or_else(|| {
            EvalError::InvalidOperation(format!("{} requires a number, got text", operation))
        })
    }

    /// Whether the value counts as true in a logical test: a boolean as it
    /// is, a number when it is not zero. Text is an error.
    pub fn is_truthy(&self, operation: &str) -> Result<bool, EvalError> {
        match self.value {
            EvalValue::Boolean(b) => Ok(b),
            _ => Ok(self.require_number(operation)? != 0.0),
        }
    }

    /// The value as display text: text as is, a bare number for a
    /// dimensionless value, `15%` for a percentage and `number unit`
    /// otherwise. Numbers are written to 15 significant digits, as Excel
    /// does, so `0.1 + 0.2` reads `0.3`.
    pub fn to_display_text(&self) -> String {
        match &self.value {
            EvalValue::Text(s) => s.clone(),
            EvalValue::Boolean(b) => boolean_text(*b).to_string(),
            EvalValue::Number(n) if self.unit.is_dimensionless() => display_number(*n),
            EvalValue::Number(n) if self.unit.canonical() == "%" => {
                format!("{}%", display_number(n * 100.0))
            }
            EvalValue::Number(n) => format!("{} {}", display_number(*n), self.unit),
        }
    }

    /// Build a boolean (`TRUE` or `FALSE`). It has no unit.
    pub fn boolean(value: bool) -> Self {
        Self {
            value: EvalValue::Boolean(value),
            unit: Unit::dimensionless(),
            warning: None,
            format: NumberFormat::General,
        }
    }

    /// Build a dimensionless number.
    pub fn scalar(value: f64) -> Self {
        Self::new(value, Unit::dimensionless())
    }

    /// Get the numeric value (a boolean reads as 1 or 0).
    ///
    /// # Panics
    /// Panics if the value is text. Call it only after checking
    /// [`EvalResult::is_number`]; otherwise use [`EvalResult::require_number`].
    pub fn numeric_value(&self) -> f64 {
        self.as_numeric().expect("Expected number, got text")
    }
}

pub use crate::core::value_format::boolean_text;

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
