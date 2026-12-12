//! Information functions: tests on a value's type, blankness and errors, and the unit of a value.
//!
//! These functions look at what an argument *is*, so unlike the rest of the
//! engine they do not fail when the argument is blank or an error.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::Unit;

const BOOLEAN: &str = "A boolean (TRUE or FALSE), with no unit. The argument may have any unit.";
const PARITY: &str =
    "A boolean (TRUE or FALSE), with no unit. The argument must be a dimensionless number: whether a quantity is even depends on its unit.";

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, arity, signature, summary, units| FunctionSpec {
        name,
        aliases: &[],
        arity,
        category: Category::Information,
        signature,
        summary,
        units,
        excel: ExcelExport::Native,
    };
    let test = |name, signature, summary| spec(name, Arity::Exact(1), signature, summary, BOOLEAN);

    registry.builtin(
        test(
            "ISNUMBER",
            "ISNUMBER(value)",
            "True when the value is a number (with or without a unit); TRUE and FALSE are not numbers.",
        ),
        |scope, args| {
            is(
                scope,
                args,
                |seen| matches!(seen, Seen::Value(v) if v.is_number()),
            )
        },
    );
    registry.builtin(
        test("ISTEXT", "ISTEXT(value)", "True when the value is text."),
        |scope, args| {
            is(
                scope,
                args,
                |seen| matches!(seen, Seen::Value(v) if v.is_text()),
            )
        },
    );
    registry.builtin(
        test(
            "ISLOGICAL",
            "ISLOGICAL(value)",
            "True when the value is a boolean (TRUE or FALSE).",
        ),
        |scope, args| {
            is(
                scope,
                args,
                |seen| matches!(seen, Seen::Value(v) if v.is_boolean()),
            )
        },
    );
    registry.builtin(
        test(
            "ISBLANK",
            "ISBLANK(value)",
            "True when the argument is a reference to a blank cell.",
        ),
        |scope, args| is(scope, args, |seen| matches!(seen, Seen::Blank)),
    );
    registry.builtin(
        test(
            "ISERROR",
            "ISERROR(value)",
            "True when the value is any error.",
        ),
        |scope, args| is(scope, args, |seen| matches!(seen, Seen::Error(_))),
    );
    registry.builtin(
        test(
            "ISERR",
            "ISERR(value)",
            "True when the value is any error except #N/A.",
        ),
        |scope, args| {
            is(
                scope,
                args,
                |seen| matches!(seen, Seen::Error(e) if !is_not_available(e)),
            )
        },
    );
    registry.builtin(
        test(
            "ISNA",
            "ISNA(value)",
            "True when the value is the #N/A error.",
        ),
        |scope, args| {
            is(
                scope,
                args,
                |seen| matches!(seen, Seen::Error(e) if is_not_available(e)),
            )
        },
    );
    registry.builtin(
        spec(
            "ISEVEN",
            Arity::Exact(1),
            "ISEVEN(number)",
            "True when the number, truncated to an integer, is even.",
            PARITY,
        ),
        |scope, args| parity(scope, args, true),
    );
    registry.builtin(
        spec(
            "ISODD",
            Arity::Exact(1),
            "ISODD(number)",
            "True when the number, truncated to an integer, is odd.",
            PARITY,
        ),
        |scope, args| parity(scope, args, false),
    );
    registry.builtin(
        spec(
            "NA",
            Arity::Exact(0),
            "NA()",
            "Returns the #N/A error, marking a value as not available.",
            "None: the result is always an error.",
        ),
        |_, _| Err(EvalError::NotAvailable("NA()".to_string())),
    );
    registry.builtin(
        spec(
            "N",
            Arity::Exact(1),
            "N(value)",
            "Converts a value to a number: a number stays as it is, TRUE is 1 and FALSE 0, text and blank cells become 0.",
            "Same unit as the argument; dimensionless for booleans, text and blanks.",
        ),
        n,
    );

    registry.builtin(
        FunctionSpec {
            name: "UNIT",
            aliases: &[],
            arity: Arity::Exact(1),
            category: Category::Units,
            signature: "UNIT(value)",
            summary: "Returns the unit of a number as text (empty text when it has no unit).",
            units: "Text; the argument may have any unit.",
            excel: ExcelExport::ValueOnly,
        },
        unit,
    );
    registry.builtin(
        FunctionSpec {
            name: "MAGNITUDE",
            aliases: &[],
            arity: Arity::Exact(1),
            category: Category::Units,
            signature: "MAGNITUDE(value)",
            summary: "Returns the bare number of a value, with its unit removed and no conversion.",
            units: "Dimensionless, whatever the argument's unit.",
            excel: ExcelExport::ValueOnly,
        },
        magnitude,
    );
}

/// Whether an error is `#N/A`. A reference to a cell whose formula
/// returned `#N/A` is `#N/A` too (the evaluator carries the kind across).
pub(super) fn is_not_available(error: &EvalError) -> bool {
    error.is_not_available()
}

/// What an argument turned out to be.
enum Seen {
    /// A reference to a blank cell.
    Blank,
    /// A number, text or a boolean.
    Value(EvalResult),
    /// Evaluation failed.
    Error(EvalError),
}

/// Look at an argument without letting a blank or an error escape.
fn inspect(scope: &CallScope<'_>, expr: &Expr) -> Seen {
    if matches!(scope.is_blank(expr), Ok(true)) {
        return Seen::Blank;
    }
    match scope.eval(expr) {
        Ok(value) => Seen::Value(value),
        Err(error) => Seen::Error(error),
    }
}

/// Like [`inspect`], for functions that pass an error on to the caller.
fn value_or_blank(scope: &CallScope<'_>, expr: &Expr) -> Result<Option<EvalResult>, EvalError> {
    match inspect(scope, expr) {
        Seen::Blank => Ok(None),
        Seen::Value(value) => Ok(Some(value)),
        Seen::Error(error) => Err(error),
    }
}

fn is(
    scope: &CallScope<'_>,
    args: &[Expr],
    test: fn(&Seen) -> bool,
) -> Result<EvalResult, EvalError> {
    Ok(EvalResult::boolean(test(&inspect(scope, &args[0]))))
}

fn parity(scope: &CallScope<'_>, args: &[Expr], even: bool) -> Result<EvalResult, EvalError> {
    // A blank cell counts as 0, as in Excel.
    let number = match value_or_blank(scope, &args[0])? {
        None => 0.0,
        Some(value) => {
            // Excel refuses a logical value here (`ISEVEN(TRUE)` is #VALUE!).
            if value.is_boolean() {
                return Err(EvalError::InvalidOperation(format!(
                    "{} requires a number, got {}",
                    scope.name(),
                    value.to_display_text()
                )));
            }
            let number = value.require_number(scope.name())?;
            if !value.unit.is_dimensionless() {
                return Err(EvalError::InvalidOperation(format!(
                    "{} requires a dimensionless number, got: {}",
                    scope.name(),
                    value.unit
                )));
            }
            number
        }
    };
    if !number.is_finite() {
        return Err(EvalError::InvalidOperation(format!(
            "{} requires a finite number",
            scope.name()
        )));
    }
    let is_even = number.trunc() % 2.0 == 0.0;
    Ok(EvalResult::boolean(is_even == even))
}

fn n(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    Ok(match value_or_blank(scope, &args[0])? {
        Some(value) if value.is_number() || value.is_boolean() => value.into_numeric(),
        _ => EvalResult::scalar(0.0),
    })
}

fn unit(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let unit = match value_or_blank(scope, &args[0])? {
        None => Unit::dimensionless(),
        Some(value) => {
            value.require_number(scope.name())?;
            value.unit
        }
    };
    Ok(EvalResult::text(unit.to_string()))
}

fn magnitude(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let number = match value_or_blank(scope, &args[0])? {
        None => 0.0,
        Some(value) => value.require_number(scope.name())?,
    };
    Ok(EvalResult::scalar(number))
}
