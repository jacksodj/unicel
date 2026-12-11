//! Descriptive statistics.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::algebra::transform_unit_exponents;
use statrs::statistics::{Data, Distribution, OrderStatistics};

pub(super) fn register(registry: &mut FunctionRegistry) {
    registry.builtin(
        FunctionSpec {
            name: "MEDIAN",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Statistical,
            signature: "MEDIAN(value1, [value2], ...)",
            summary: "Middle value of the numbers.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        median,
    );
    registry.builtin(
        FunctionSpec {
            name: "STDEV",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Statistical,
            signature: "STDEV(value1, value2, ...)",
            summary: "Sample standard deviation.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        stdev,
    );
    registry.builtin(
        FunctionSpec {
            name: "VAR",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Statistical,
            signature: "VAR(value1, value2, ...)",
            summary: "Sample variance.",
            units: "Square of the first value's unit.",
            excel: ExcelExport::Native,
        },
        var,
    );
}

fn median(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    let mut data = Data::new(numbers);
    Ok(EvalResult::new(data.median(), unit))
}

fn stdev(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 2)?;
    let stdev = Data::new(numbers).std_dev().ok_or_else(|| {
        EvalError::InvalidOperation("Failed to compute standard deviation".to_string())
    })?;
    Ok(EvalResult::new(stdev, unit))
}

fn var(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 2)?;
    let variance = Data::new(numbers)
        .variance()
        .ok_or_else(|| EvalError::InvalidOperation("Failed to compute variance".to_string()))?;
    Ok(EvalResult::new(
        variance,
        transform_unit_exponents(&unit, 2.0),
    ))
}
