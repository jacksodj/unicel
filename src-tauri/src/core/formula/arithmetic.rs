//! Unit-aware arithmetic on evaluated values.
//!
//! This is the one implementation of what `+ - * /`, negation and comparison
//! mean for `(number, unit)` pairs. The evaluator and every formula function
//! go through it, so a rule such as "addition converts the right operand to
//! the left operand's unit" is stated exactly once.
//!
//! # Rules
//! - **Add / subtract**: when the operands share a dimension the result takes
//!   the left operand's unit and the right operand is converted to it. When
//!   they do not (`5m + 10s`, or `5m + 3`), the operation **fails soft**: it is
//!   carried out on the raw numbers, the result is dimensionless, and a
//!   warning is raised. If either operand of `+` is text, the operands are
//!   concatenated instead.
//! - **Aggregation** ([`Arithmetic::align_all`], behind `SUM`, `AVERAGE`,
//!   `MIN` and the rest): the same fail-soft rule. Values that share a
//!   dimension are expressed in the first value's unit; a mixed set is taken
//!   as raw numbers with a dimensionless result and a warning.
//! - **Multiply / divide**: units combine and matching units cancel
//!   (`mi/hr * hr -> mi`). Cancelling across scales applies the conversion
//!   factor to the value (`100 MB * $/KB`). A percentage acts as a pure
//!   multiplier and disappears from the result unit.
//! - **Power**: the exponent must be dimensionless; the base's unit exponents
//!   are multiplied by it.
//! - **Concatenation** (`&`): both operands become text.
//! - **Comparison**: numbers must share a dimension and are compared in the
//!   left operand's unit; there is no meaningful answer to `5m > 10s`, so
//!   that is an error. Text compares with text, ignoring case. Booleans
//!   compare as Excel orders values: `FALSE < TRUE`, and a boolean is
//!   greater than any number or text (`TRUE > 5`, and `TRUE = 1` is false).
//!
//! # Booleans
//! A boolean has no unit. In `+ - * / ^` and negation it reads as the
//! dimensionless number 1 or 0, as in Excel (`TRUE + 1` is 2).
//!
//! # Dates
//! A date is a serial number shown with a date format
//! ([`NumberFormat`]). Adding or subtracting keeps the format as Excel
//! shows it: a date plus or minus a plain number is a date, and so is a
//! date plus or minus a duration in a day-based unit (`3 day`, `12 hr`),
//! which is converted to days first, with no warning. A date plus (or
//! minus) a time of day is a date and time, and a time plus a time a time.
//! A date minus a date is a plain number of days, and every other operation
//! gives a General number.
//!
//! # Conversion
//! Every conversion (aligning operands, cancelling across scales) goes
//! through the unit conversion service, [`Converter`], built by
//! [`formula_converter`] from the [`RateSource`] the arithmetic was given:
//! inside a workbook that is the workbook's currency rates (its unit
//! preferences), the same rates display converts with, so a formula and a
//! displayed value always agree (the owner's decision of December 2026,
//! which settles D37; see D57). A currency without a rate there, and arithmetic
//! created without one ([`Arithmetic::new`]), use the unit library's fixed
//! rates.
//!
//! # Warnings
//! A fail-soft operation records its warning in the [`WarningSink`] the
//! arithmetic was created with (the evaluator supplies one and attaches what
//! it collects to the final result), so the warning survives whatever is
//! computed from the dimensionless value afterwards.

use super::value::{EvalError, EvalResult, EvalValue, NumberFormat};
use crate::core::units::algebra::transform_unit_exponents_in;
use crate::core::units::algebra::{
    build_unit_from_symbols, cancel_and_convert_units, extract_unit_symbols, is_percentage_unit,
};
use crate::core::units::{Converter, LibraryRates, RateSource, Unit, UnitLibrary};
use crate::core::value_format::serial_in_days;
use std::cell::RefCell;
use std::cmp::Ordering;

/// Collects the warnings raised while one formula is evaluated.
pub type WarningSink = RefCell<Vec<String>>;

/// The converter formulas use: the unit library, with currency rates from
/// `rates` where it has one and the library's fixed rate otherwise.
///
/// Formulas follow the workbook's currency rates (owner decision, see D57): a workbook passes
/// its unit preferences here, exactly as display does
/// (`core::conversion::display_converter`), so one rule decides both. A
/// formula evaluated without a workbook passes [`LibraryRates`].
pub fn formula_converter<'a>(library: &'a UnitLibrary, rates: &'a dyn RateSource) -> Converter<'a> {
    Converter::with_rates(library, rates)
}

/// Unit-aware arithmetic bound to a unit library.
#[derive(Clone, Copy)]
pub struct Arithmetic<'a> {
    converter: Converter<'a>,
    warnings: Option<&'a WarningSink>,
}

impl<'a> Arithmetic<'a> {
    /// Create arithmetic that converts with `library` at its fixed currency
    /// rates. Warnings are attached to the results of `add`/`subtract` only;
    /// use [`Arithmetic::with_warnings`] to collect all of them.
    pub fn new(library: &'a UnitLibrary) -> Self {
        Self::with_rates(library, &LibraryRates)
    }

    /// Create arithmetic that converts currencies at `rates` (a workbook's
    /// unit preferences), falling back to the library's fixed rates.
    pub fn with_rates(library: &'a UnitLibrary, rates: &'a dyn RateSource) -> Self {
        Self {
            converter: formula_converter(library, rates),
            warnings: None,
        }
    }

    /// Create arithmetic that also records every warning in `sink`.
    pub fn with_warnings(library: &'a UnitLibrary, sink: &'a WarningSink) -> Self {
        Self::with_rates(library, &LibraryRates).recording(sink)
    }

    /// The same arithmetic, also recording every warning in `sink`.
    pub fn recording(self, sink: &'a WarningSink) -> Self {
        Self {
            warnings: Some(sink),
            ..self
        }
    }

    /// Record a warning (once) in the sink, if there is one.
    pub fn warn(&self, message: &str) {
        if let Some(sink) = self.warnings {
            let mut sink = sink.borrow_mut();
            if !sink.iter().any(|m| m == message) {
                sink.push(message.to_string());
            }
        }
    }

    /// The unit library in use.
    pub fn library(&self) -> &'a UnitLibrary {
        self.converter.library()
    }

    /// The conversion service in use.
    pub fn converter(&self) -> Converter<'a> {
        self.converter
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

        self.converter
            .convert_unit(number, &value.unit, target)
            .map_err(|_| incompatible())
    }

    /// Express every value in the unit of the first one.
    ///
    /// Returns the converted numbers and that common unit. An empty slice
    /// yields no numbers and the dimensionless unit.
    ///
    /// Fails soft: if the values do not all share the first value's
    /// dimension, the raw numbers are returned with the dimensionless unit
    /// and a warning is recorded. Text is still an error.
    pub fn align_all(
        &self,
        values: &[EvalResult],
        operation: &str,
    ) -> Result<(Vec<f64>, Unit), EvalError> {
        let Some(first) = values.first() else {
            return Ok((Vec::new(), Unit::dimensionless()));
        };
        let unit = first.unit.clone();
        let mut numbers = Vec::with_capacity(values.len());
        for value in values {
            match self.align(value, &unit, operation) {
                Ok(number) => numbers.push(number),
                Err(EvalError::IncompatibleUnits { .. }) => {
                    self.warn(&incompatible_warning(operation, &unit, &value.unit));
                    let raw = values
                        .iter()
                        .map(|v| v.require_number(operation))
                        .collect::<Result<Vec<_>, _>>()?;
                    return Ok((raw, Unit::dimensionless()));
                }
                Err(other) => return Err(other),
            }
        }
        Ok((numbers, unit))
    }

    /// `left + right`, or concatenation when either side is text. A date
    /// plus a plain number or a day-based duration (in either order) is a
    /// date.
    pub fn add(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        if left.is_text() || right.is_text() {
            return Ok(EvalResult::text(format!(
                "{}{}",
                display_for_concat(left),
                display_for_concat(right)
            )));
        }
        if let Some(moved) = self.moved_date(left, right, 1.0) {
            return Ok(moved);
        }
        if let Some(moved) = self.moved_date(right, left, 1.0) {
            return Ok(moved);
        }
        let format = match (date_format(left), date_format(right)) {
            (Some(format), None) if is_plain(right) => format,
            (None, Some(format)) if is_plain(left) => format,
            (Some(a), Some(b)) => with_time(a, b).unwrap_or(NumberFormat::General),
            _ => NumberFormat::General,
        };
        Ok(self
            .additive(left, right, |a, b| a + b, "add")?
            .with_format(format))
    }

    /// `left - right`. A date minus a plain number or a day-based duration
    /// is a date; a date minus a date is a plain number.
    pub fn subtract(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        if let Some(moved) = self.moved_date(left, right, -1.0) {
            return Ok(moved);
        }
        let format = match (date_format(left), date_format(right)) {
            (Some(format), None) if is_plain(right) => format,
            // A date less a time of day is a date and time.
            (Some(NumberFormat::Date | NumberFormat::DateTime), Some(NumberFormat::Time)) => {
                NumberFormat::DateTime
            }
            _ => NumberFormat::General,
        };
        Ok(self
            .additive(left, right, |a, b| a - b, "subtract")?
            .with_format(format))
    }

    /// `date + sign * duration` when `date` is a date (a dimensionless
    /// serial with a date or time format) and `duration` is a number in a
    /// day-based time unit: the duration in days moves the date, which keeps
    /// its format. `None` for anything else.
    fn moved_date(
        &self,
        date: &EvalResult,
        duration: &EvalResult,
        sign: f64,
    ) -> Option<EvalResult> {
        let format = date_format(date)?;
        if duration.unit.is_dimensionless() || !duration.format.is_general() {
            return None;
        }
        let serial = date.as_number()?;
        let days = serial_in_days(duration.as_number()?, &duration.unit, self.library())?;
        Some(EvalResult::scalar(serial + sign * days).with_format(format))
    }

    /// Shared rule for operations that need both operands in one unit and
    /// return a result in the left operand's unit.
    ///
    /// Fails soft when the units are incompatible: `op` is applied to the
    /// raw numbers, the result is dimensionless and carries a warning.
    pub fn additive(
        &self,
        left: &EvalResult,
        right: &EvalResult,
        op: impl Fn(f64, f64) -> f64,
        operation: &str,
    ) -> Result<EvalResult, EvalError> {
        let text_error =
            || EvalError::InvalidOperation(format!("Cannot {} with text values", operation));
        let left_value = left.as_numeric().ok_or_else(text_error)?;
        let right_value = right.as_numeric().ok_or_else(text_error)?;

        if left.unit.is_dimensionless() && right.unit.is_dimensionless() {
            return Ok(EvalResult::scalar(op(left_value, right_value)));
        }

        match self.align(right, &left.unit, operation) {
            Ok(right_aligned) => Ok(EvalResult::new(
                op(left_value, right_aligned),
                left.unit.clone(),
            )),
            Err(EvalError::IncompatibleUnits { .. }) => {
                let warning = incompatible_warning(operation, &left.unit, &right.unit);
                self.warn(&warning);
                Ok(EvalResult::scalar(op(left_value, right_value)).with_warning(warning))
            }
            Err(other) => Err(other),
        }
    }

    /// `left * right` with unit combination and cancellation.
    pub fn multiply(&self, left: &EvalResult, right: &EvalResult) -> Result<EvalResult, EvalError> {
        let text_error =
            || EvalError::InvalidOperation("Cannot multiply with text values".to_string());
        let left_value = left.as_numeric().ok_or_else(text_error)?;
        let right_value = right.as_numeric().ok_or_else(text_error)?;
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
        let left_value = left.as_numeric().ok_or_else(text_error)?;
        let right_value = right.as_numeric().ok_or_else(text_error)?;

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
                build_unit_from_symbols(right_denominator, right_numerator, self.library()),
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
        let base_value = base.as_numeric().ok_or_else(text_error)?;
        let exponent_value = exponent.as_numeric().ok_or_else(text_error)?;
        if !exponent.unit.is_dimensionless() {
            return Err(EvalError::InvalidOperation(format!(
                "Exponent must be dimensionless, got: {}",
                exponent.unit
            )));
        }

        let unit = if exponent_value == 0.0 {
            Unit::dimensionless()
        } else {
            transform_unit_exponents_in(&base.unit, exponent_value, self.library())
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
            .as_numeric()
            .ok_or_else(|| EvalError::InvalidOperation("Cannot negate a text value".to_string()))?;
        Ok(EvalResult::new(-number, value.unit.clone()))
    }

    /// Order two values.
    ///
    /// Returns `None` when a number is NaN. Errors when the operands are a
    /// number and text, or numbers of different dimensions. A boolean
    /// orders as in Excel: `FALSE < TRUE`, and above every number and text.
    pub fn compare(
        &self,
        left: &EvalResult,
        right: &EvalResult,
    ) -> Result<Option<Ordering>, EvalError> {
        match (&left.value, &right.value) {
            (EvalValue::Boolean(a), EvalValue::Boolean(b)) => Ok(Some(a.cmp(b))),
            (EvalValue::Boolean(_), _) => Ok(Some(Ordering::Greater)),
            (_, EvalValue::Boolean(_)) => Ok(Some(Ordering::Less)),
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
            cancel_and_convert_units(numerator, denominator, &self.converter);
        EvalResult::new(
            value * factor,
            build_unit_from_symbols(numerator, denominator, self.library()),
        )
    }
}

/// The date or time format of a value that is a date: a dimensionless
/// number shown as a date or a time.
fn date_format(value: &EvalResult) -> Option<NumberFormat> {
    (value.is_number() && value.unit.is_dimensionless() && value.format.is_date_or_time())
        .then_some(value.format)
}

/// The format of a date or time plus a time of day: a date (with or
/// without a time) plus a time is a date and time, and a time plus a time
/// is a time. Any other sum of two dates is not a date (`None`).
fn with_time(a: NumberFormat, b: NumberFormat) -> Option<NumberFormat> {
    use NumberFormat::{Date, DateTime, Time};
    match (a, b) {
        (Date | DateTime, Time) | (Time, Date | DateTime) => Some(DateTime),
        (Time, Time) => Some(Time),
        _ => None,
    }
}

/// Whether a value is a plain number: dimensionless, shown as General.
fn is_plain(value: &EvalResult) -> bool {
    value.is_number() && value.unit.is_dimensionless() && value.format.is_general()
}

/// How a value reads when it is joined to text with `+` or `&`.
fn display_for_concat(value: &EvalResult) -> String {
    value.to_display_text()
}

/// The warning for an operation carried out on values whose units cannot be
/// reconciled.
fn incompatible_warning(operation: &str, left: &Unit, right: &Unit) -> String {
    let describe = |unit: &Unit| {
        if unit.is_dimensionless() {
            "a plain number".to_string()
        } else {
            unit.to_string()
        }
    };
    format!(
        "Incompatible units: cannot {} {} and {}. Calculated on the raw numbers; the result is dimensionless.",
        operation,
        describe(left),
        describe(right)
    )
}
