//! Unit-aware arithmetic on evaluated values.
//!
//! This is the one implementation of what `+ - * /`, negation and comparison
//! mean for `(number, unit)` pairs. The evaluator and every formula function
//! go through it, so a rule such as "addition converts the right operand to
//! the left operand's unit" is stated exactly once.
//!
//! # Rules
//! - **Add / subtract**: operands must share a dimension. The result takes the
//!   left operand's unit; the right operand is converted to it. If either
//!   operand of `+` is text, the operands are concatenated instead.
//! - **Multiply / divide**: units combine and matching units cancel
//!   (`mi/hr * hr -> mi`). Cancelling across scales applies the conversion
//!   factor to the value (`100 MB * $/KB`). A percentage acts as a pure
//!   multiplier and disappears from the result unit.
//! - **Power**: the exponent must be dimensionless; the base's unit exponents
//!   are multiplied by it.
//! - **Concatenation** (`&`): both operands become text.
//! - **Comparison**: numbers must share a dimension and are compared in the
//!   left operand's unit. Text compares with text, ignoring case.

use super::value::{EvalError, EvalResult, EvalValue};
use crate::core::units::algebra::transform_unit_exponents;
use crate::core::units::algebra::{
    build_unit_from_symbols, cancel_and_convert_units, convert_compound_unit, extract_unit_symbols,
    is_percentage_unit,
};
use crate::core::units::{Unit, UnitLibrary};
use std::cmp::Ordering;

/// Unit-aware arithmetic bound to a unit library.
#[derive(Clone, Copy)]
pub struct Arithmetic<'a> {
    library: &'a UnitLibrary,
}

impl<'a> Arithmetic<'a> {
    /// Create arithmetic that converts with `library`.
    pub fn new(library: &'a UnitLibrary) -> Self {
        Self { library }
    }

    /// The unit library in use.
    pub fn library(&self) -> &'a UnitLibrary {
        self.library
    }

    /// Express `value` in `target`, converting if the units differ.
    ///
    /// Errors with [`EvalError::IncompatibleUnits`] when the dimensions differ
    /// or no conversion is known, and with `InvalidOperation` for text.
    pub fn align(
        &self,
        value: &EvalResult,
        target: &Unit,
        operation: &str,
    ) -> Result<f64, EvalError> {
        let number = value.require_number(operation)?;
        let incompatible = || EvalError::IncompatibleUnits {
            operation: operation.to_string(),
            left: target.to_string(),
            right: value.unit.to_string(),
        };

        if !value.unit.is_compatible(target) {
            return Err(incompatible());
        }
        if value.unit.is_equal(target) {
            return Ok(number);
        }

        self.library
            .convert(number, value.unit.canonical(), target.canonical())
            .or_else(|| {
                convert_compound_unit(
                    number,
                    value.unit.canonical(),
                    target.canonical(),
                    self.library,
                )
            })
            .ok_or_else(incompatible)
    }

    /// Express every value in the unit of the first one.
    ///
    /// Returns the converted numbers and that common unit. An empty slice
    /// yields no numbers and the dimensionless unit.
    pub fn align_all(
        &self,
        values: &[EvalResult],
        operation: &str,
    ) -> Result<(Vec<f64>, Unit), EvalError> {
        let Some(first) = values.first() else {
            return Ok((Vec::new(), Unit::dimensionless()));
        };
        let unit = first.unit.clone();
        let numbers = values
            .iter()
            .map(|v| self.align(v, &unit, operation))
            .collect::<Result<Vec<_>, _>>()?;
        Ok((numbers, unit))
    }

    /// `left + right`, or concatenation when either side is text.
    pub fn add(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        if left.is_text() || right.is_text() {
            return Ok(EvalResult::text(format!(
                "{}{}",
                display_for_concat(left),
                display_for_concat(right)
            )));
        }
        self.additive(left, right, |a, b| a + b, "add")
    }

    /// `left - right`.
    pub fn subtract(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        self.additive(left, right, |a, b| a - b, "subtract")
    }

    /// Shared rule for operations that need both operands in one unit and
    /// return a result in the left operand's unit.
    pub fn additive(
        &self,
        left: &EvalResult,
        right: &EvalResult,
        op: impl Fn(f64, f64) -> f64,
        operation: &str,
    ) -> Result<EvalResult, EvalError> {
        let text_error =
            || EvalError::InvalidOperation(format!("Cannot {} with text values", operation));
        let left_value = left.as_number().ok_or_else(text_error)?;
        let right_value = right.as_number().ok_or_else(text_error)?;

        if left.unit.is_dimensionless() && right.unit.is_dimensionless() {
            return Ok(EvalResult::scalar(op(left_value, right_value)));
        }

        let right_aligned = self
            .align(right, &left.unit, operation)
            .map_err(|e| match e {
                // Report operands in the order the user wrote them.
                EvalError::IncompatibleUnits { operation, .. } => EvalError::IncompatibleUnits {
                    operation,
                    left: left.unit.to_string(),
                    right: right.unit.to_string(),
                },
                other => other,
            })?;

        Ok(EvalResult::new(
            op(left_value, right_aligned),
            left.unit.clone(),
        ))
    }

    /// `left * right` with unit combination and cancellation.
    pub fn multiply(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        let text_error =
            || EvalError::InvalidOperation("Cannot multiply with text values".to_string());
        let left_value = left.as_number().ok_or_else(text_error)?;
        let right_value = right.as_number().ok_or_else(text_error)?;
        let value = left_value * right_value;

        let left_percent = is_percentage_unit(&left.unit);
        let right_percent = is_percentage_unit(&right.unit);

        // A percentage is a pure multiplier: it drops out of the unit.
        if left_percent && right_percent {
            return Ok(EvalResult::scalar(value));
        }
        if left_percent {
            return Ok(EvalResult::new(value, right.unit.clone()));
        }
        if right_percent {
            return Ok(EvalResult::new(value, left.unit.clone()));
        }

        if left.unit.is_dimensionless() {
            return Ok(EvalResult::new(value, right.unit.clone()));
        }
        if right.unit.is_dimensionless() {
            return Ok(EvalResult::new(value, left.unit.clone()));
        }

        let (mut numerator, mut denominator) = extract_unit_symbols(&left.unit);
        let (right_numerator, right_denominator) = extract_unit_symbols(&right.unit);
        for (symbol, power) in right_numerator {
            *numerator.entry(symbol).or_insert(0) += power;
        }
        for (symbol, power) in right_denominator {
            *denominator.entry(symbol).or_insert(0) += power;
        }

        Ok(self.cancelled(value, numerator, denominator))
    }

    /// `left / right` with unit combination and cancellation.
    pub fn divide(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        let text_error =
            || EvalError::InvalidOperation("Cannot divide with text values".to_string());
        let left_value = left.as_number().ok_or_else(text_error)?;
        let right_value = right.as_number().ok_or_else(text_error)?;

        if right_value == 0.0 {
            return Err(EvalError::DivisionByZero);
        }
        let value = left_value / right_value;

        let left_percent = is_percentage_unit(&left.unit);
        let right_percent = is_percentage_unit(&right.unit);

        if left_percent && right_percent {
            return Ok(EvalResult::scalar(value));
        }
        if right_percent {
            return Ok(EvalResult::new(value, left.unit.clone()));
        }
        if right.unit.is_dimensionless() {
            // Covers "both dimensionless" and "percentage over a plain number".
            return Ok(EvalResult::new(
                value,
                if left_percent {
                    Unit::dimensionless()
                } else {
                    left.unit.clone()
                },
            ));
        }
        if left_percent || left.unit.is_dimensionless() {
            // 1 / unit: the right operand's unit, inverted.
            let (right_numerator, right_denominator) = extract_unit_symbols(&right.unit);
            return Ok(EvalResult::new(
                value,
                build_unit_from_symbols(right_denominator, right_numerator, self.library),
            ));
        }

        let (mut numerator, mut denominator) = extract_unit_symbols(&left.unit);
        let (right_numerator, right_denominator) = extract_unit_symbols(&right.unit);
        for (symbol, power) in right_numerator {
            *denominator.entry(symbol).or_insert(0) += power;
        }
        for (symbol, power) in right_denominator {
            *numerator.entry(symbol).or_insert(0) += power;
        }

        Ok(self.cancelled(value, numerator, denominator))
    }

    /// `base ^ exponent`. The exponent must be dimensionless; the base's
    /// unit exponents are multiplied by it (`(5 m)^2` is `25 m^2`).
    pub fn power(&self, base: &EvalResult, exponent: &EvalResult) -> Result<EvalResult, EvalError> {
        let text_error =
            || EvalError::InvalidOperation("Cannot raise text values to a power".to_string());
        let base_value = base.as_number().ok_or_else(text_error)?;
        let exponent_value = exponent.as_number().ok_or_else(text_error)?;
        if !exponent.unit.is_dimensionless() {
            return Err(EvalError::InvalidOperation(format!(
                "Exponent must be dimensionless, got: {}",
                exponent.unit
            )));
        }

        let unit = if exponent_value == 0.0 {
            Unit::dimensionless()
        } else {
            transform_unit_exponents(&base.unit, exponent_value)
        };
        Ok(EvalResult::new(base_value.powf(exponent_value), unit))
    }

    /// `left & right`: both operands as text, joined.
    pub fn concat(&self, left: &EvalResult, right: &EvalResult) -> EvalResult {
        EvalResult::text(format!(
            "{}{}",
            display_for_concat(left),
            display_for_concat(right)
        ))
    }

    /// `-value`.
    pub fn negate(&self, value: &EvalResult) -> Result<EvalResult, EvalError> {
        let number = value
            .as_number()
            .ok_or_else(|| EvalError::InvalidOperation("Cannot negate a text value".to_string()))?;
        Ok(EvalResult::new(-number, value.unit.clone()))
    }

    /// Order two values.
    ///
    /// Returns `None` when a number is NaN. Errors when the operands are a
    /// number and text, or numbers of different dimensions.
    pub fn compare(
        &self,
        left: &EvalResult,
        right: &EvalResult,
    ) -> Result<Option<Ordering>, EvalError> {
        match (&left.value, &right.value) {
            (EvalValue::Text(a), EvalValue::Text(b)) => {
                Ok(Some(a.to_lowercase().cmp(&b.to_lowercase())))
            }
            (EvalValue::Number(a), EvalValue::Number(_)) => {
                let b = self
                    .align(right, &left.unit, "comparison")
                    .map_err(|e| match e {
                        EvalError::IncompatibleUnits { operation, .. } => {
                            EvalError::IncompatibleUnits {
                                operation,
                                left: left.unit.to_string(),
                                right: right.unit.to_string(),
                            }
                        }
                        other => other,
                    })?;
                Ok(a.partial_cmp(&b))
            }
            _ => Err(EvalError::InvalidOperation(
                "Cannot compare a number with text".to_string(),
            )),
        }
    }

    /// Cancel matching symbols, apply the conversion factor that cancelling
    /// across scales produced, and build the result unit.
    fn cancelled(
        &self,
        value: f64,
        numerator: std::collections::HashMap<String, i32>,
        denominator: std::collections::HashMap<String, i32>,
    ) -> EvalResult {
        let (numerator, denominator, factor) =
            cancel_and_convert_units(numerator, denominator, self.library);
        EvalResult::new(
            value * factor,
            build_unit_from_symbols(numerator, denominator, self.library),
        )
    }
}

/// How a value reads when it is joined to text with `+` or `&`.
fn display_for_concat(value: &EvalResult) -> String {
    value.to_display_text()
}
