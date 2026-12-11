//! Aggregates over ranges and argument lists.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};

pub(super) fn register(registry: &mut FunctionRegistry) {
    registry.builtin(
        FunctionSpec {
            name: "SUM",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Aggregate,
            signature: "SUM(value1, [value2], ...)",
            summary: "Adds numbers.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        sum,
    );
    registry.builtin(
        FunctionSpec {
            name: "AVERAGE",
            aliases: &[],
            arity: Arity::AtLeast(1),
            category: Category::Aggregate,
            signature: "AVERAGE(value1, [value2], ...)",
            summary: "Arithmetic mean of numbers.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        average,
    );
    registry.builtin(
        FunctionSpec {
            name: "COUNT",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Aggregate,
            signature: "COUNT(value1, [value2], ...)",
            summary: "Counts numeric cells in ranges, plus each other argument.",
            units: "Dimensionless.",
            excel: ExcelExport::Native,
        },
        count,
    );
    registry.builtin(
        FunctionSpec {
            name: "MIN",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Aggregate,
            signature: "MIN(value1, [value2], ...)",
            summary: "Smallest number.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        min,
    );
    registry.builtin(
        FunctionSpec {
            name: "MAX",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Aggregate,
            signature: "MAX(value1, [value2], ...)",
            summary: "Largest number.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        max,
    );
}

fn sum(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers(args)?;
    Ok(EvalResult::new(numbers.iter().sum(), unit))
}

fn average(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    Ok(EvalResult::new(
        numbers.iter().sum::<f64>() / numbers.len() as f64,
        unit,
    ))
}

fn count(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    Ok(EvalResult::scalar(scope.values(args)?.len() as f64))
}

fn min(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    Ok(EvalResult::new(
        numbers.into_iter().fold(f64::INFINITY, f64::min),
        unit,
    ))
}

fn max(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    Ok(EvalResult::new(
        numbers.into_iter().fold(f64::NEG_INFINITY, f64::max),
        unit,
    ))
}
