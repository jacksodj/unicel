//! Conditionals, boolean logic and comparison functions.
//!
//! Booleans are the dimensionless numbers 1 (true) and 0 (false); any
//! non-zero number counts as true.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};
use std::cmp::Ordering;

const BOOLEAN: &str = "Dimensionless (1 for true, 0 for false).";
const COMPARES: &str =
    "Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit.";

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, arity, signature, summary, units, excel| FunctionSpec {
        name,
        aliases: &[],
        arity,
        category: Category::Logical,
        signature,
        summary,
        units,
        excel,
    };

    registry.builtin(
        spec(
            "IF",
            Arity::Exact(3),
            "IF(condition, value_if_true, value_if_false)",
            "Returns one of two values depending on a condition.",
            "Unit of whichever branch is returned.",
            ExcelExport::Native,
        ),
        if_fn,
    );
    registry.builtin(
        spec(
            "AND",
            Arity::AtLeast(1),
            "AND(condition1, [condition2], ...)",
            "True when every condition is true.",
            BOOLEAN,
            ExcelExport::Native,
        ),
        and,
    );
    registry.builtin(
        spec(
            "OR",
            Arity::AtLeast(1),
            "OR(condition1, [condition2], ...)",
            "True when any condition is true.",
            BOOLEAN,
            ExcelExport::Native,
        ),
        or,
    );
    registry.builtin(
        spec(
            "NOT",
            Arity::Exact(1),
            "NOT(condition)",
            "Reverses a condition.",
            BOOLEAN,
            ExcelExport::Native,
        ),
        not,
    );

    registry.builtin(
        spec(
            "GT",
            Arity::Exact(2),
            "GT(left, right)",
            "True when left is greater than right.",
            COMPARES,
            ExcelExport::Operator(">"),
        ),
        |scope, args| compare(scope, args, |o| o == Some(Ordering::Greater)),
    );
    registry.builtin(
        spec(
            "LT",
            Arity::Exact(2),
            "LT(left, right)",
            "True when left is less than right.",
            COMPARES,
            ExcelExport::Operator("<"),
        ),
        |scope, args| compare(scope, args, |o| o == Some(Ordering::Less)),
    );
    registry.builtin(
        spec(
            "GTE",
            Arity::Exact(2),
            "GTE(left, right)",
            "True when left is greater than or equal to right.",
            COMPARES,
            ExcelExport::Operator(">="),
        ),
        |scope, args| {
            compare(scope, args, |o| {
                matches!(o, Some(Ordering::Greater | Ordering::Equal))
            })
        },
    );
    registry.builtin(
        spec(
            "LTE",
            Arity::Exact(2),
            "LTE(left, right)",
            "True when left is less than or equal to right.",
            COMPARES,
            ExcelExport::Operator("<="),
        ),
        |scope, args| {
            compare(scope, args, |o| {
                matches!(o, Some(Ordering::Less | Ordering::Equal))
            })
        },
    );
    registry.builtin(
        spec(
            "EQ",
            Arity::Exact(2),
            "EQ(left, right)",
            "True when the two values are equal.",
            COMPARES,
            ExcelExport::Operator("="),
        ),
        |scope, args| compare(scope, args, |o| o == Some(Ordering::Equal)),
    );
    registry.builtin(
        spec(
            "NE",
            Arity::Exact(2),
            "NE(left, right)",
            "True when the two values differ.",
            COMPARES,
            ExcelExport::Operator("<>"),
        ),
        |scope, args| compare(scope, args, |o| o != Some(Ordering::Equal)),
    );
}

fn if_fn(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    if scope.eval(&args[0])?.is_truthy("IF")? {
        scope.eval(&args[1])
    } else {
        scope.eval(&args[2])
    }
}

fn and(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    for arg in args {
        if !scope.eval(arg)?.is_truthy("AND")? {
            return Ok(EvalResult::boolean(false));
        }
    }
    Ok(EvalResult::boolean(true))
}

fn or(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    for arg in args {
        if scope.eval(arg)?.is_truthy("OR")? {
            return Ok(EvalResult::boolean(true));
        }
    }
    Ok(EvalResult::boolean(false))
}

fn not(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    Ok(EvalResult::boolean(
        !scope.eval(&args[0])?.is_truthy("NOT")?,
    ))
}

fn compare(
    scope: &CallScope<'_>,
    args: &[Expr],
    test: fn(Option<Ordering>) -> bool,
) -> Result<EvalResult, EvalError> {
    let left = scope.eval(&args[0])?;
    let right = scope.eval(&args[1])?;
    Ok(EvalResult::boolean(test(
        scope.arithmetic().compare(&left, &right)?,
    )))
}
