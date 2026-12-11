//! Rounding, sign, remainder, roots and powers.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::algebra::transform_unit_exponents;

const PRESERVES_UNIT: &str = "Same unit as the argument.";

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
            "Rounds to a number of decimal places (0 by default).",
            PRESERVES_UNIT,
            ExcelExport::Custom,
        ),
        round,
    );
    registry.builtin(
        spec(
            "FLOOR",
            &[],
            Arity::Exact(1),
            "FLOOR(value)",
            "Rounds down to an integer.",
            PRESERVES_UNIT,
            ExcelExport::Custom,
        ),
        |scope, args| map_number(scope, args, f64::floor),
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
            Arity::Exact(1),
            "TRUNC(value)",
            "Drops the fractional part.",
            PRESERVES_UNIT,
            ExcelExport::Native,
        ),
        |scope, args| map_number(scope, args, f64::trunc),
    );
    registry.builtin(
        spec(
            "MOD",
            &[],
            Arity::Exact(2),
            "MOD(dividend, divisor)",
            "Remainder after division.",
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

fn round(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?;
    let decimals = match args.get(1) {
        Some(arg) => scope.number(arg)?.require_number(scope.name())?.round() as i32,
        None => 0,
    };
    let multiplier = 10f64.powi(decimals);
    let rounded = (value.require_number(scope.name())? * multiplier).round() / multiplier;
    Ok(EvalResult::new(rounded, value.unit))
}

fn ceiling(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.eval(&args[0])?;
    let number = value.as_number().ok_or_else(|| {
        EvalError::InvalidOperation("CEILING requires a numeric first argument".to_string())
    })?;

    let significance = match args.get(1) {
        None => 1.0,
        Some(arg) => {
            let significance = scope.eval(arg)?;
            let raw = significance.as_number().ok_or_else(|| {
                EvalError::InvalidOperation("CEILING significance must be numeric".to_string())
            })?;
            // A bare number is taken to be in the value's unit, and a unit on
            // the significance is taken as given when the value has none.
            if significance.unit.is_dimensionless() || value.unit.is_dimensionless() {
                raw
            } else {
                scope
                    .arithmetic()
                    .align(&significance, &value.unit, "CEILING")
                    .map_err(|e| match e {
                        EvalError::IncompatibleUnits { operation, .. } => {
                            EvalError::IncompatibleUnits {
                                operation,
                                left: value.unit.to_string(),
                                right: significance.unit.to_string(),
                            }
                        }
                        other => other,
                    })?
            }
        }
    };

    if significance == 0.0 {
        return Err(EvalError::InvalidOperation(
            "CEILING significance cannot be zero".to_string(),
        ));
    }

    let result = if significance == 1.0 {
        number.ceil()
    } else {
        (number / significance).ceil() * significance
    };
    Ok(EvalResult::new(result, value.unit))
}

fn modulo(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let dividend = scope.number(&args[0])?;
    let divisor = scope.number(&args[1])?;
    // The divisor is expressed in the dividend's unit. A divisor of another
    // dimension is an error: a remainder has no fail-soft reading.
    let value = dividend.require_number(scope.name())?;
    let divisor = scope
        .arithmetic()
        .align(&divisor, &dividend.unit, scope.name())?;
    Ok(EvalResult::new(value % divisor, dividend.unit))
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
