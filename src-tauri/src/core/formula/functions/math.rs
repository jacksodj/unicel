//! Rounding, sign, remainder, roots and powers, logarithms, trigonometry,
//! products, integer arithmetic and random numbers.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::context::CellContent;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::algebra::transform_unit_exponents;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

const PRESERVES_UNIT: &str = "Same unit as the argument.";
const PRESERVES_VALUE_UNIT: &str =
    "Same unit as the value; the number of places must be dimensionless.";
const PURE_NUMBER: &str = "The argument must be dimensionless; the result is dimensionless.";
const PURE_NUMBERS: &str = "The arguments must be dimensionless; the result is dimensionless.";
const RADIANS_IN: &str =
    "The angle is a dimensionless number of radians; the result is dimensionless.";
const RADIANS_OUT: &str =
    "The argument must be dimensionless; the result is a dimensionless number of radians.";

/// Largest whole number an `f64` holds exactly (2^53). Integer functions
/// refuse anything bigger rather than return a rounded answer.
const MAX_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, aliases, arity, signature, summary, units, excel| FunctionSpec {
        name,
        aliases,
        arity,
        category: Category::Math,
        signature,
        summary,
        units,
        excel,
    };

    registry.builtin(
        spec(
            "ABS",
            &[],
            Arity::Exact(1),
            "ABS(value)",
            "Absolute value.",
            PRESERVES_UNIT,
            ExcelExport::Native,
        ),
        |scope, args| map_number(scope, args, f64::abs),
    );
    registry.builtin(
        spec(
            "ROUND",
            &[],
            Arity::Between(1, 2),
            "ROUND(value, [decimals])",
            "Rounds half away from zero to a number of decimal places (0 by default).",
            PRESERVES_VALUE_UNIT,
            ExcelExport::Custom,
        ),
        |scope, args| round_with(scope, args, half_away),
    );
    registry.builtin(
        spec(
            "FLOOR",
            &[],
            Arity::Between(1, 2),
            "FLOOR(value, [significance])",
            "Rounds down to an integer, or to a multiple of significance.",
            "Same unit as the value; significance is converted to it.",
            ExcelExport::Custom,
        ),
        floor,
    );
    registry.builtin(
        spec(
            "CEILING",
            &["CEIL"],
            Arity::Between(1, 2),
            "CEILING(value, [significance])",
            "Rounds up to an integer, or to a multiple of significance.",
            "Same unit as the value; significance is converted to it.",
            ExcelExport::Custom,
        ),
        ceiling,
    );
    registry.builtin(
        spec(
            "TRUNC",
            &[],
            Arity::Between(1, 2),
            "TRUNC(value, [digits])",
            "Drops the fractional part, or the digits after a number of decimal places.",
            PRESERVES_VALUE_UNIT,
            ExcelExport::Native,
        ),
        |scope, args| round_with(scope, args, toward_zero),
    );
    registry.builtin(
        spec(
            "MOD",
            &[],
            Arity::Exact(2),
            "MOD(dividend, divisor)",
            "Remainder after division, with the sign of the divisor.",
            "Unit of the dividend; the divisor is converted to it.",
            ExcelExport::Native,
        ),
        modulo,
    );
    registry.builtin(
        spec(
            "SIGN",
            &[],
            Arity::Exact(1),
            "SIGN(value)",
            "-1, 0 or 1 according to the sign of the value.",
            "Dimensionless.",
            ExcelExport::Native,
        ),
        sign,
    );
    registry.builtin(
        spec(
            "SQRT",
            &[],
            Arity::Exact(1),
            "SQRT(value)",
            "Square root.",
            "Unit exponents are halved (m^2 becomes m).",
            ExcelExport::Native,
        ),
        sqrt,
    );
    registry.builtin(
        spec(
            "POWER",
            &[],
            Arity::Exact(2),
            "POWER(base, exponent)",
            "Raises the base to a dimensionless exponent.",
            "Unit exponents are multiplied by the exponent (m to the 2 is m^2).",
            ExcelExport::Native,
        ),
        power,
    );
    registry.builtin(
        spec(
            "ROUNDUP",
            &[],
            Arity::Between(1, 2),
            "ROUNDUP(value, [digits])",
            "Rounds away from zero to a number of decimal places (0 by default).",
            PRESERVES_VALUE_UNIT,
            ExcelExport::Custom,
        ),
        |scope, args| round_with(scope, args, away_from_zero),
    );
    registry.builtin(
        spec(
            "ROUNDDOWN",
            &[],
            Arity::Between(1, 2),
            "ROUNDDOWN(value, [digits])",
            "Rounds toward zero to a number of decimal places (0 by default).",
            PRESERVES_VALUE_UNIT,
            ExcelExport::Custom,
        ),
        |scope, args| round_with(scope, args, toward_zero),
    );
    registry.builtin(
        spec(
            "INT",
            &[],
            Arity::Exact(1),
            "INT(value)",
            "Rounds down to the nearest integer (toward negative infinity).",
            PRESERVES_UNIT,
            ExcelExport::Native,
        ),
        |scope, args| map_number(scope, args, f64::floor),
    );
    registry.builtin(
        spec(
            "MROUND",
            &[],
            Arity::Exact(2),
            "MROUND(value, multiple)",
            "Rounds to the nearest multiple; value and multiple must have the same sign.",
            "Same unit as the value; the multiple is converted to it.",
            ExcelExport::Native,
        ),
        mround,
    );
    registry.builtin(
        spec(
            "EVEN",
            &[],
            Arity::Exact(1),
            "EVEN(value)",
            "Rounds away from zero to the nearest even integer.",
            PRESERVES_UNIT,
            ExcelExport::Native,
        ),
        |scope, args| map_number(scope, args, even),
    );
    registry.builtin(
        spec(
            "ODD",
            &[],
            Arity::Exact(1),
            "ODD(value)",
            "Rounds away from zero to the nearest odd integer.",
            PRESERVES_UNIT,
            ExcelExport::Native,
        ),
        |scope, args| map_number(scope, args, odd),
    );
    registry.builtin(
        spec(
            "EXP",
            &[],
            Arity::Exact(1),
            "EXP(value)",
            "e raised to the power of the value.",
            PURE_NUMBER,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::exp),
    );
    registry.builtin(
        spec(
            "LN",
            &[],
            Arity::Exact(1),
            "LN(value)",
            "Natural logarithm of a positive number.",
            PURE_NUMBER,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::ln),
    );
    registry.builtin(
        spec(
            "LOG",
            &[],
            Arity::Between(1, 2),
            "LOG(value, [base])",
            "Logarithm of a positive number in a base (10 by default).",
            PURE_NUMBERS,
            ExcelExport::Native,
        ),
        log,
    );
    registry.builtin(
        spec(
            "LOG10",
            &[],
            Arity::Exact(1),
            "LOG10(value)",
            "Base-10 logarithm of a positive number.",
            PURE_NUMBER,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::log10),
    );
    registry.builtin(
        spec(
            "PI",
            &[],
            Arity::Exact(0),
            "PI()",
            "The constant pi.",
            "Dimensionless.",
            ExcelExport::Native,
        ),
        |_, _| Ok(EvalResult::scalar(std::f64::consts::PI)),
    );
    registry.builtin(
        spec(
            "SIN",
            &[],
            Arity::Exact(1),
            "SIN(angle)",
            "Sine of an angle in radians.",
            RADIANS_IN,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::sin),
    );
    registry.builtin(
        spec(
            "COS",
            &[],
            Arity::Exact(1),
            "COS(angle)",
            "Cosine of an angle in radians.",
            RADIANS_IN,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::cos),
    );
    registry.builtin(
        spec(
            "TAN",
            &[],
            Arity::Exact(1),
            "TAN(angle)",
            "Tangent of an angle in radians.",
            RADIANS_IN,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::tan),
    );
    registry.builtin(
        spec(
            "ASIN",
            &[],
            Arity::Exact(1),
            "ASIN(value)",
            "Arcsine, in radians, of a number from -1 to 1.",
            RADIANS_OUT,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::asin),
    );
    registry.builtin(
        spec(
            "ACOS",
            &[],
            Arity::Exact(1),
            "ACOS(value)",
            "Arccosine, in radians, of a number from -1 to 1.",
            RADIANS_OUT,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::acos),
    );
    registry.builtin(
        spec(
            "ATAN",
            &[],
            Arity::Exact(1),
            "ATAN(value)",
            "Arctangent in radians.",
            RADIANS_OUT,
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::atan),
    );
    registry.builtin(
        spec(
            "ATAN2",
            &[],
            Arity::Exact(2),
            "ATAN2(x_num, y_num)",
            "Angle in radians from the x-axis to the point (x_num, y_num).",
            "The arguments must be dimensionless; the result is a dimensionless number of radians.",
            ExcelExport::Native,
        ),
        atan2,
    );
    registry.builtin(
        spec(
            "DEGREES",
            &[],
            Arity::Exact(1),
            "DEGREES(angle)",
            "Converts radians to degrees.",
            "The angle is a dimensionless number of radians; the result is a dimensionless number of degrees.",
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::to_degrees),
    );
    registry.builtin(
        spec(
            "RADIANS",
            &[],
            Arity::Exact(1),
            "RADIANS(angle)",
            "Converts degrees to radians.",
            "The angle is a dimensionless number of degrees; the result is a dimensionless number of radians.",
            ExcelExport::Native,
        ),
        |scope, args| pure(scope, args, f64::to_radians),
    );
    registry.builtin(
        spec(
            "PRODUCT",
            &[],
            Arity::AtLeast(1),
            "PRODUCT(value1, [value2], ...)",
            "Multiplies all the values; ranges contribute their numeric cells, and no values at all give 0.",
            "Units multiply and cancel as with * (2 m times 3 m is 6 m^2).",
            ExcelExport::Native,
        ),
        product,
    );
    registry.builtin(
        spec(
            "SUMPRODUCT",
            &[],
            Arity::AtLeast(1),
            "SUMPRODUCT(range1, [range2], ...)",
            "Multiplies ranges of the same shape cell by cell and adds the products; non-numeric cells count as 0.",
            "Units multiply within each product; the sum is in the first product's unit and the other products are converted to it.",
            ExcelExport::Native,
        ),
        sumproduct,
    );
    registry.builtin(
        spec(
            "SUMSQ",
            &[],
            Arity::AtLeast(1),
            "SUMSQ(value1, [value2], ...)",
            "Sum of the squares of the values.",
            "Square of the first value's unit; the other values are converted to it first.",
            ExcelExport::Native,
        ),
        sumsq,
    );
    registry.builtin(
        spec(
            "QUOTIENT",
            &[],
            Arity::Exact(2),
            "QUOTIENT(numerator, denominator)",
            "Integer part of a division.",
            "Units divide and cancel as with / (7 m over 2 s is 3 m/s).",
            ExcelExport::Native,
        ),
        quotient,
    );
    registry.builtin(
        spec(
            "GCD",
            &[],
            Arity::AtLeast(1),
            "GCD(value1, [value2], ...)",
            "Greatest common divisor of non-negative numbers, truncated to integers.",
            "The values must be dimensionless; the result is dimensionless.",
            ExcelExport::Native,
        ),
        gcd,
    );
    registry.builtin(
        spec(
            "LCM",
            &[],
            Arity::AtLeast(1),
            "LCM(value1, [value2], ...)",
            "Least common multiple of non-negative numbers, truncated to integers.",
            "The values must be dimensionless; the result is dimensionless.",
            ExcelExport::Native,
        ),
        lcm,
    );
    registry.builtin(
        spec(
            "FACT",
            &[],
            Arity::Exact(1),
            "FACT(number)",
            "Factorial of a non-negative number, truncated to an integer (170 at most).",
            PURE_NUMBER,
            ExcelExport::Native,
        ),
        fact,
    );
    registry.builtin(
        spec(
            "COMBIN",
            &[],
            Arity::Exact(2),
            "COMBIN(number, number_chosen)",
            "Number of ways to choose number_chosen items from number items, ignoring order.",
            PURE_NUMBERS,
            ExcelExport::Native,
        ),
        combin,
    );
    registry.builtin(
        spec(
            "RAND",
            &[],
            Arity::Exact(0),
            "RAND()",
            "A random number, at least 0 and less than 1, new on every evaluation.",
            "Dimensionless.",
            ExcelExport::Native,
        ),
        |_, _| Ok(EvalResult::scalar(next_random())),
    );
    registry.builtin(
        spec(
            "RANDBETWEEN",
            &[],
            Arity::Exact(2),
            "RANDBETWEEN(bottom, top)",
            "A random whole number from bottom to top, both included.",
            "Unit of bottom; top is converted to it.",
            ExcelExport::Native,
        ),
        randbetween,
    );
}

/// Apply a unit-preserving function to the single numeric argument.
fn map_number(
    scope: &CallScope<'_>,
    args: &[Expr],
    f: fn(f64) -> f64,
) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?;
    Ok(EvalResult::new(
        f(value.require_number(scope.name())?),
        value.unit,
    ))
}

fn ceiling(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = first_number(scope, args)?;
    let number = value.require_number(scope.name())?;
    let significance = match args.get(1) {
        None => 1.0,
        Some(arg) => in_unit_of(scope, &value, arg, "significance")?,
    };
    if significance == 0.0 {
        return Err(EvalError::InvalidOperation(
            "CEILING significance cannot be zero".to_string(),
        ));
    }
    Ok(EvalResult::new(
        up(number / significance) * significance + 0.0,
        value.unit,
    ))
}

fn floor(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = first_number(scope, args)?;
    let number = value.require_number(scope.name())?;
    let significance = match args.get(1) {
        None => 1.0,
        Some(arg) => in_unit_of(scope, &value, arg, "significance")?,
    };
    if significance == 0.0 {
        return Err(EvalError::DivisionByZero);
    }
    if number > 0.0 && significance < 0.0 {
        return Err(EvalError::InvalidOperation(
            "FLOOR of a positive value needs a positive significance".to_string(),
        ));
    }
    Ok(EvalResult::new(
        down(number / significance) * significance + 0.0,
        value.unit,
    ))
}

fn modulo(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let dividend = first_number(scope, args)?;
    let number = dividend.require_number(scope.name())?;
    // Unlike CEILING's significance, a bare divisor under a unit-carrying
    // dividend is a unit mismatch: both operands must share a dimension.
    let divisor_value = scope.number(&args[1])?;
    let divisor = scope
        .arithmetic()
        .align(&divisor_value, &dividend.unit, scope.name())
        .map_err(|e| in_written_order(e, &dividend, &divisor_value))?;
    if divisor == 0.0 {
        return Err(EvalError::DivisionByZero);
    }
    // Rust's `%` takes the dividend's sign; Excel's MOD the divisor's.
    let remainder = number % divisor;
    let remainder = if remainder != 0.0 && (remainder < 0.0) != (divisor < 0.0) {
        remainder + divisor
    } else {
        remainder
    };
    Ok(EvalResult::new(remainder + 0.0, dividend.unit))
}

/// Rewrite an alignment error so it names the operands in the order the
/// user wrote them.
fn in_written_order(error: EvalError, left: &EvalResult, right: &EvalResult) -> EvalError {
    match error {
        EvalError::IncompatibleUnits { operation, .. } => EvalError::IncompatibleUnits {
            operation,
            left: left.unit.to_string(),
            right: right.unit.to_string(),
        },
        other => other,
    }
}

fn sign(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?.require_number(scope.name())?;
    Ok(EvalResult::scalar(if value == 0.0 {
        0.0
    } else {
        value.signum()
    }))
}

fn sqrt(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?;
    let number = value.require_number(scope.name())?;
    if number < 0.0 {
        return Err(EvalError::InvalidOperation(
            "SQRT of negative number is not supported (complex numbers not supported)".to_string(),
        ));
    }
    Ok(EvalResult::new(
        number.sqrt(),
        transform_unit_exponents(&value.unit, 0.5),
    ))
}

fn power(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let base = scope.number(&args[0])?;
    let exponent = scope.number(&args[1])?;
    scope.arithmetic().power(&base, &exponent)
}

// ---------------------------------------------------------------------------
// Rounding
// ---------------------------------------------------------------------------

/// Allowance for binary floating point when deciding which side of a rounding
/// boundary a scaled value is on. `4.35 * 100` is `434.99999999999994`, yet
/// Excel (which works to 15 significant digits) truncates 4.35 to two places
/// as 4.35, not 4.34. The allowance is a few units in the last place and
/// never more than a billionth, so it cannot move a value that is honestly
/// short of the boundary.
fn fuzz(x: f64) -> f64 {
    (x.abs() * 4.0 * f64::EPSILON).min(1e-9)
}

/// Round to the nearest integer, halves away from zero.
fn half_away(x: f64) -> f64 {
    (x + fuzz(x).copysign(x)).round()
}

/// Round toward zero.
fn toward_zero(x: f64) -> f64 {
    (x + fuzz(x).copysign(x)).trunc()
}

/// Round away from zero.
fn away_from_zero(x: f64) -> f64 {
    (x.abs() - fuzz(x)).ceil().copysign(x)
}

/// Round toward negative infinity.
fn down(x: f64) -> f64 {
    (x + fuzz(x)).floor()
}

/// Round toward positive infinity.
fn up(x: f64) -> f64 {
    (x - fuzz(x)).ceil()
}

/// Round `x` at `digits` decimal places with `mode`. Negative digits round to
/// the left of the decimal point (`-2` is hundreds).
fn at_digits(x: f64, digits: i32, mode: fn(f64) -> f64) -> f64 {
    let digits = digits.clamp(-308, 308);
    let scale = 10f64.powi(digits.abs());
    let rounded = if digits >= 0 {
        mode(x * scale) / scale
    } else {
        // Dividing by the exact power of ten keeps whole results whole.
        mode(x / scale) * scale
    };
    if rounded.is_finite() {
        rounded + 0.0 // turns -0 into 0
    } else {
        // More digits than an f64 has: nothing to round.
        x
    }
}

/// The first argument, which must be a number (its unit is kept).
fn first_number(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    scope.number(&args[0])
}

/// `NAME(value, [digits])`: round the value at a number of decimal places,
/// keeping its unit.
fn round_with(
    scope: &CallScope<'_>,
    args: &[Expr],
    mode: fn(f64) -> f64,
) -> Result<EvalResult, EvalError> {
    let value = first_number(scope, args)?;
    let digits = match args.get(1) {
        // Excel truncates a fractional digit count. The cast saturates.
        Some(arg) => scope.dimensionless(arg, "digits")?.trunc() as i32,
        None => 0,
    };
    Ok(EvalResult::new(
        at_digits(value.require_number(scope.name())?, digits, mode),
        value.unit,
    ))
}

/// A step argument (significance, multiple) expressed in the unit of `value`.
///
/// A bare number is taken to be in the value's unit, and a unit on the step
/// is taken as given when the value has none.
fn in_unit_of(
    scope: &CallScope<'_>,
    value: &EvalResult,
    arg: &Expr,
    what: &str,
) -> Result<f64, EvalError> {
    let step = scope.eval(arg)?;
    let raw = step.as_number().ok_or_else(|| {
        EvalError::InvalidOperation(format!("{} {} must be numeric", scope.name(), what))
    })?;
    if step.unit.is_dimensionless() || value.unit.is_dimensionless() {
        return Ok(raw);
    }
    scope
        .arithmetic()
        .align(&step, &value.unit, scope.name())
        .map_err(|e| in_written_order(e, value, &step))
}

fn mround(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = first_number(scope, args)?;
    let number = value.require_number(scope.name())?;
    let multiple = in_unit_of(scope, &value, &args[1], "multiple")?;
    if multiple == 0.0 || number == 0.0 {
        return Ok(EvalResult::new(0.0, value.unit));
    }
    if (number < 0.0) != (multiple < 0.0) {
        return Err(EvalError::InvalidOperation(
            "MROUND value and multiple must have the same sign".to_string(),
        ));
    }
    Ok(EvalResult::new(
        half_away(number / multiple) * multiple,
        value.unit,
    ))
}

/// Nearest even integer away from zero.
fn even(x: f64) -> f64 {
    ((x.abs() / 2.0).ceil() * 2.0).copysign(x) + 0.0
}

/// Nearest odd integer away from zero (zero rounds to 1).
fn odd(x: f64) -> f64 {
    (((x.abs() - 1.0) / 2.0).ceil().max(0.0) * 2.0 + 1.0).copysign(x)
}

// ---------------------------------------------------------------------------
// Pure-number functions: logarithms, trigonometry, integer arithmetic
// ---------------------------------------------------------------------------

/// The error for a result that is not a finite real number (Excel's `#NUM!`).
fn not_a_number(scope: &CallScope<'_>, input: impl std::fmt::Display) -> EvalError {
    EvalError::InvalidOperation(format!(
        "{}({}) is not a finite real number",
        scope.name(),
        input
    ))
}

/// Apply a function of one dimensionless number. A result that is not a
/// finite real number (`LN(0)`, `ASIN(2)`, `EXP(1000)`) is an error.
fn pure(scope: &CallScope<'_>, args: &[Expr], f: fn(f64) -> f64) -> Result<EvalResult, EvalError> {
    let x = scope.dimensionless(&args[0], &format!("{} argument", scope.name()))?;
    let y = f(x);
    if y.is_finite() {
        Ok(EvalResult::scalar(y))
    } else {
        Err(not_a_number(scope, x))
    }
}

fn log(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let x = scope.dimensionless(&args[0], "LOG value")?;
    let base = match args.get(1) {
        Some(arg) => scope.dimensionless(arg, "LOG base")?,
        None => 10.0,
    };
    // Written so that NaN is rejected too.
    if !(x > 0.0 && x.is_finite()) {
        return Err(not_a_number(scope, x));
    }
    if !(base > 0.0 && base.is_finite()) {
        return Err(EvalError::InvalidOperation(format!(
            "LOG base must be positive, got: {}",
            base
        )));
    }
    if base == 1.0 {
        return Err(EvalError::DivisionByZero);
    }
    // The dedicated functions are exact for exact powers (LOG(8, 2) is 3).
    let result = if base == 10.0 {
        x.log10()
    } else if base == 2.0 {
        x.log2()
    } else {
        x.ln() / base.ln()
    };
    Ok(EvalResult::scalar(result))
}

fn atan2(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let x = scope.dimensionless(&args[0], "ATAN2 x_num")?;
    let y = scope.dimensionless(&args[1], "ATAN2 y_num")?;
    if x == 0.0 && y == 0.0 {
        return Err(EvalError::DivisionByZero);
    }
    let angle = y.atan2(x);
    if angle.is_finite() {
        Ok(EvalResult::scalar(angle))
    } else {
        Err(not_a_number(scope, format!("{}, {}", x, y)))
    }
}

/// Flatten the arguments into non-negative whole numbers (truncated, as in
/// Excel). Units, negative numbers and numbers too large to be exact are
/// errors.
fn whole_numbers(scope: &CallScope<'_>, args: &[Expr]) -> Result<Vec<u64>, EvalError> {
    scope
        .values(args)?
        .iter()
        .map(|value| {
            let number = value.require_number(scope.name())?;
            if !value.unit.is_dimensionless() {
                return Err(EvalError::InvalidOperation(format!(
                    "{} values must be dimensionless, got: {}",
                    scope.name(),
                    value.unit
                )));
            }
            // NaN is outside every range, so it is rejected too.
            if !(0.0..MAX_EXACT_INTEGER).contains(&number) {
                return Err(EvalError::InvalidOperation(format!(
                    "{} values must be non-negative and below 2^53, got: {}",
                    scope.name(),
                    number
                )));
            }
            Ok(number.trunc() as u64)
        })
        .collect()
}

fn gcd_of(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn gcd(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let numbers = whole_numbers(scope, args)?;
    Ok(EvalResult::scalar(
        numbers.into_iter().fold(0, gcd_of) as f64
    ))
}

fn lcm(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let numbers = whole_numbers(scope, args)?;
    if numbers.is_empty() || numbers.contains(&0) {
        return Ok(EvalResult::scalar(0.0));
    }
    let mut result: u64 = 1;
    for number in numbers {
        result = (result / gcd_of(result, number))
            .checked_mul(number)
            .filter(|&lcm| (lcm as f64) < MAX_EXACT_INTEGER)
            .ok_or_else(|| {
                EvalError::InvalidOperation(
                    "LCM result is too large to represent exactly".to_string(),
                )
            })?;
    }
    Ok(EvalResult::scalar(result as f64))
}

fn fact(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let number = scope.dimensionless(&args[0], "FACT number")?;
    // 170! is the largest factorial an f64 holds. NaN is outside the range.
    if !(0.0..171.0).contains(&number) {
        return Err(EvalError::InvalidOperation(format!(
            "FACT number must be from 0 to 170, got: {}",
            number
        )));
    }
    let n = number.trunc() as u32;
    Ok(EvalResult::scalar((1..=n).map(f64::from).product()))
}

fn combin(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let n = scope.dimensionless(&args[0], "COMBIN number")?.trunc();
    let k = scope
        .dimensionless(&args[1], "COMBIN number_chosen")?
        .trunc();
    // Written so that NaN is rejected too.
    if !(k >= 0.0 && n >= k && n.is_finite()) {
        return Err(EvalError::InvalidOperation(format!(
            "COMBIN needs number >= number_chosen >= 0, got: {} and {}",
            n, k
        )));
    }
    // C(n, k) = C(n, n - k); the smaller count keeps the loop short. Each
    // step at least doubles the running value while n >= 2k, so the loop
    // either finishes or overflows within about a thousand steps.
    let k = k.min(n - k);
    let mut result = 1.0_f64;
    let mut i = 1.0_f64;
    while i <= k {
        result = result * (n - k + i) / i;
        if !result.is_finite() {
            return Err(EvalError::InvalidOperation(
                "COMBIN result is too large".to_string(),
            ));
        }
        i += 1.0;
    }
    // Every partial product is a whole number; rounding removes the error
    // the divisions introduce.
    Ok(EvalResult::scalar(if result < MAX_EXACT_INTEGER {
        result.round()
    } else {
        result
    }))
}

// ---------------------------------------------------------------------------
// Products
// ---------------------------------------------------------------------------

fn product(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let values = scope.values(args)?;
    let Some((first, rest)) = values.split_first() else {
        // Only ranges with no numeric cells: Excel returns 0.
        return Ok(EvalResult::scalar(0.0));
    };
    first.require_number(scope.name())?;
    let arithmetic = scope.arithmetic();
    rest.iter()
        .try_fold(first.clone(), |acc, value| arithmetic.multiply(&acc, value))
}

fn sumproduct(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let grids = args
        .iter()
        .map(|arg| scope.grid(arg))
        .collect::<Result<Vec<_>, _>>()?;
    let first = &grids[0];
    if grids
        .iter()
        .any(|g| g.width() != first.width() || g.height() != first.height())
    {
        return Err(EvalError::InvalidOperation(
            "SUMPRODUCT ranges must have the same shape".to_string(),
        ));
    }

    let arithmetic = scope.arithmetic();
    let mut products = Vec::new();
    // Only positions where the first grid holds something can have a
    // product, so the first grid's entries are visited, in order.
    for (index, _) in first.entries() {
        // A blank or text cell makes its whole product 0, so the position
        // adds nothing and has no say in the unit.
        let factors: Option<Vec<EvalResult>> = grids
            .iter()
            .map(|g| g.at(index).and_then(CellContent::as_number))
            .collect();
        let Some(factors) = factors else { continue };
        let Some((head, tail)) = factors.split_first() else {
            continue;
        };
        products.push(
            tail.iter()
                .try_fold(head.clone(), |acc, value| arithmetic.multiply(&acc, value))?,
        );
    }

    let (numbers, unit) = arithmetic.align_all(&products, scope.name())?;
    Ok(EvalResult::new(numbers.iter().sum(), unit))
}

fn sumsq(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers(args)?;
    let Some(&first) = numbers.first() else {
        return Ok(EvalResult::scalar(0.0));
    };
    // Squaring one value through the shared multiplication rule gives the
    // unit every square has, since all values are now in the same unit.
    let sample = EvalResult::new(first, unit);
    let squared_unit = scope.arithmetic().multiply(&sample, &sample)?.unit;
    Ok(EvalResult::new(
        numbers.iter().map(|n| n * n).sum(),
        squared_unit,
    ))
}

fn quotient(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let numerator = scope.number(&args[0])?;
    let denominator = scope.number(&args[1])?;
    let ratio = scope.arithmetic().divide(&numerator, &denominator)?;
    Ok(EvalResult::new(
        ratio.require_number(scope.name())?.trunc() + 0.0,
        ratio.unit,
    ))
}

// ---------------------------------------------------------------------------
// Random numbers
// ---------------------------------------------------------------------------

/// A uniform random number in `[0, 1)`.
///
/// A SplitMix64 sequence seeded once from the system clock: plenty for
/// spreadsheet sampling, not for cryptography.
fn next_random() -> f64 {
    const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
    static STATE: OnceLock<AtomicU64> = OnceLock::new();
    let state = STATE.get_or_init(|| {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() as u64)
            .unwrap_or(GAMMA);
        AtomicU64::new(seed)
    });
    let mut z = state
        .fetch_add(GAMMA, Ordering::Relaxed)
        .wrapping_add(GAMMA);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // The top 53 bits are every f64 mantissa value, so the result is < 1.
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn randbetween(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let bottom = scope.number(&args[0])?;
    let top_value = scope.number(&args[1])?;
    let top = scope
        .arithmetic()
        .align(&top_value, &bottom.unit, scope.name())
        .map_err(|e| in_written_order(e, &bottom, &top_value))?;
    // Only whole numbers inside the bounds can come out.
    let low = bottom.require_number(scope.name())?.ceil();
    let high = top.floor();
    // Written so that NaN is rejected too.
    if !(low <= high && low.is_finite() && high.is_finite()) {
        return Err(EvalError::InvalidOperation(format!(
            "RANDBETWEEN needs bottom <= top with a whole number between them, got: {} and {}",
            low, high
        )));
    }
    let pick = low + (next_random() * (high - low + 1.0)).floor();
    Ok(EvalResult::new(pick.min(high) + 0.0, bottom.unit))
}
