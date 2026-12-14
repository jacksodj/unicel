//! Conditionals, boolean logic and comparison functions.
//!
//! Tests and comparisons return booleans (`TRUE`, `FALSE`), which have no
//! unit. A condition may be a boolean or a number, as in Excel: any
//! non-zero number counts as true; text is an error.
//!
//! `AND`, `OR` and `XOR` read ranges as Excel does: the booleans and
//! numbers in a range (or a referenced cell) count, its text and blank
//! cells are skipped, and a call that finds no value at all is an error.

use super::information::is_not_available;
use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::context::CellContent;
use crate::core::formula::value::{EvalError, EvalResult};
use std::cmp::Ordering;

const BOOLEAN: &str =
    "A boolean (TRUE or FALSE), with no unit. Conditions are booleans or numbers \
     (non-zero is true); in a range, booleans and numbers count and text and blanks are skipped.";
const COMPARES: &str =
    "A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right \
     is converted to the left's unit. A boolean is greater than any number or text, as in Excel.";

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
            Arity::Between(2, 3),
            "IF(condition, value_if_true, [value_if_false])",
            "Returns one of two values depending on a condition; only the chosen branch is \
             evaluated. Without value_if_false, a false condition returns FALSE.",
            "Unit of whichever branch is returned.",
            ExcelExport::Native,
        ),
        if_fn,
    );
    registry.builtin(
        spec(
            "IFS",
            Arity::AtLeast(2),
            "IFS(condition1, value1, [condition2, value2], ...)",
            "Returns the value paired with the first true condition; #N/A when none is true.",
            "Unit of the value that is returned.",
            ExcelExport::Native,
        ),
        ifs,
    );
    registry.builtin(
        spec(
            "SWITCH",
            Arity::AtLeast(3),
            "SWITCH(expression, value1, result1, [value2, result2], ..., [default])",
            "Returns the result paired with the first value equal to the expression, or the \
             default; #N/A when nothing matches and there is no default.",
            "Unit of the result that is returned. Values are compared after unit conversion \
             (100cm matches 1m); a value of another dimension or type does not match.",
            ExcelExport::Native,
        ),
        switch,
    );
    registry.builtin(
        spec(
            "XOR",
            Arity::AtLeast(1),
            "XOR(condition1, [condition2], ...)",
            "True when an odd number of conditions are true.",
            BOOLEAN,
            ExcelExport::Native,
        ),
        xor,
    );
    registry.builtin(
        spec(
            "IFERROR",
            Arity::Exact(2),
            "IFERROR(value, value_if_error)",
            "Returns value, or value_if_error when value is any error.",
            "Unit of whichever argument is returned.",
            ExcelExport::Native,
        ),
        |scope, args| if_failed(scope, args, |_| true),
    );
    registry.builtin(
        spec(
            "IFNA",
            Arity::Exact(2),
            "IFNA(value, value_if_na)",
            "Returns value, or value_if_na when value is the #N/A error; other errors pass through.",
            "Unit of whichever argument is returned.",
            ExcelExport::Native,
        ),
        |scope, args| if_failed(scope, args, is_not_available),
    );
    registry.builtin(
        spec(
            "TRUE",
            Arity::Exact(0),
            "TRUE()",
            "The logical value true.",
            "A boolean, with no unit.",
            ExcelExport::Native,
        ),
        |_, _| Ok(EvalResult::boolean(true)),
    );
    registry.builtin(
        spec(
            "FALSE",
            Arity::Exact(0),
            "FALSE()",
            "The logical value false.",
            "A boolean, with no unit.",
            ExcelExport::Native,
        ),
        |_, _| Ok(EvalResult::boolean(false)),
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
    } else if let Some(otherwise) = args.get(2) {
        scope.eval(otherwise)
    } else {
        Ok(EvalResult::boolean(false))
    }
}

fn ifs(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    if !args.len().is_multiple_of(2) {
        return Err(EvalError::InvalidOperation(
            "IFS requires condition and value pairs (an even number of arguments)".to_string(),
        ));
    }
    for pair in args.as_chunks::<2>().0 {
        if scope.eval(&pair[0])?.is_truthy("IFS")? {
            return scope.eval(&pair[1]);
        }
    }
    Err(EvalError::NotAvailable(
        "IFS found no true condition".to_string(),
    ))
}

fn switch(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let subject = scope.eval(&args[0])?;
    let (cases, remainder) = args[1..].as_chunks::<2>();
    let default = remainder.first();
    for case in cases {
        let candidate = scope.eval(&case[0])?;
        // A candidate that cannot be compared (another type or dimension)
        // simply does not match.
        if let Ok(Some(Ordering::Equal)) = scope.arithmetic().compare(&subject, &candidate) {
            return scope.eval(&case[1]);
        }
    }
    match default {
        Some(default) => scope.eval(default),
        None => Err(EvalError::NotAvailable(
            "SWITCH found no matching value".to_string(),
        )),
    }
}

fn xor(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let conditions = conditions(scope, args)?;
    Ok(EvalResult::boolean(
        conditions.into_iter().filter(|&c| c).count() % 2 == 1,
    ))
}

/// The conditions `AND`, `OR` and `XOR` test, as Excel reads them: a value
/// given directly is a condition (a boolean, or a number that is true when
/// not zero; text is an error); a range or a cell reference contributes its
/// booleans and numbers and skips its text and blank cells. A cell in
/// error fails the call. No condition at all is an error, as in Excel.
fn conditions(scope: &CallScope<'_>, args: &[Expr]) -> Result<Vec<bool>, EvalError> {
    let mut conditions = Vec::new();
    for arg in args {
        if !scope.is_reference(arg) {
            conditions.push(scope.eval(arg)?.is_truthy(scope.name())?);
            continue;
        }
        let grid = scope.grid(arg)?;
        for (_, content) in grid.entries() {
            match content {
                CellContent::Boolean(b) => conditions.push(*b),
                CellContent::Number(n, _) => conditions.push(*n != 0.0),
                CellContent::Error(message) => return Err(EvalError::from_cell_error(message)),
                CellContent::Text(_) | CellContent::Empty | CellContent::Missing => {}
            }
        }
    }
    if conditions.is_empty() {
        return Err(EvalError::InvalidOperation(format!(
            "{} found no TRUE/FALSE value or number to test",
            scope.name()
        )));
    }
    Ok(conditions)
}

/// `IFERROR` and `IFNA`: the first argument, or the second (evaluated only
/// then) when the first fails with an error `catches` accepts. A reference
/// to a blank cell is not an error: it counts as 0, as in Excel.
fn if_failed(
    scope: &CallScope<'_>,
    args: &[Expr],
    catches: fn(&EvalError) -> bool,
) -> Result<EvalResult, EvalError> {
    if matches!(scope.is_blank(&args[0]), Ok(true)) {
        return Ok(EvalResult::scalar(0.0));
    }
    match scope.eval(&args[0]) {
        Err(error) if catches(&error) => scope.eval(&args[1]),
        outcome => outcome,
    }
}

fn and(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    Ok(EvalResult::boolean(
        conditions(scope, args)?.into_iter().all(|c| c),
    ))
}

fn or(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    Ok(EvalResult::boolean(
        conditions(scope, args)?.into_iter().any(|c| c),
    ))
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
