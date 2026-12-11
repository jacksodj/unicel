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
