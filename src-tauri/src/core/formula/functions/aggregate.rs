//! Aggregates over ranges and argument lists.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::context::{CellContent, Grid};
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
    registry.builtin(
        FunctionSpec {
            name: "COUNTA",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Aggregate,
            signature: "COUNTA(value1, [value2], ...)",
            summary: "Counts cells that are not blank, plus each other argument.",
            units: "Dimensionless; units of the counted values are ignored.",
            excel: ExcelExport::Native,
        },
        counta,
    );
    registry.builtin(
        FunctionSpec {
            name: "COUNTBLANK",
            aliases: &[],
            arity: Arity::Exact(1),
            category: Category::Aggregate,
            signature: "COUNTBLANK(range)",
            summary: "Counts blank cells in a range; a cell holding empty text counts as blank.",
            units: "Dimensionless.",
            excel: ExcelExport::Native,
        },
        countblank,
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
    // Only numbers count: text, blanks and errors do not, whether they sit
    // in a range or in a single referenced cell. Blanks are never stored
    // entries, so only the entries are read.
    let numbers: usize = scope
        .grids(args)?
        .iter()
        .map(|grid| {
            grid.entries()
                .filter(|(_, content)| matches!(content, CellContent::Number(..)))
                .count()
        })
        .sum();
    Ok(EvalResult::scalar(numbers as f64))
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

fn counta(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let filled: usize = scope.grids(args)?.iter().map(filled_cells).sum();
    Ok(EvalResult::scalar(filled as f64))
}

fn countblank(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    // Every position is blank except the entries that hold something: the
    // count is arithmetic, so a huge range costs its entries, not its area.
    // Empty text counts as blank, as in Excel.
    let blank: usize = scope
        .grids(args)?
        .iter()
        .map(|grid| {
            let not_blank = grid
                .entries()
                .filter(|(_, content)| match content {
                    CellContent::Text(text) => !text.is_empty(),
                    other => !other.is_blank(),
                })
                .count();
            grid.len() - not_blank
        })
        .fold(0usize, usize::saturating_add);
    Ok(EvalResult::scalar(blank as f64))
}

/// Positions of a grid that are not blank (blanks are never entries, but
/// an entry can be a stored empty cell).
fn filled_cells(grid: &Grid) -> usize {
    grid.entries()
        .filter(|(_, content)| !content.is_blank())
        .count()
}
