//! Functions that exist because values carry units.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::address::CellAddr;
use crate::core::formula::ast::Expr;
use crate::core::formula::context::CellContent;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::algebra::convert_compound_unit;
use crate::core::units::{parse_unit, BaseDimension, Unit};

pub(super) fn register(registry: &mut FunctionRegistry) {
    registry.builtin(
        FunctionSpec {
            name: "CONVERT",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Units,
            signature: "CONVERT(value, target_unit)",
            summary: "Converts a value to another unit of the same dimension. \
                      The target is written as a unit literal (1km) or a cell reference.",
            units: "The target unit.",
            excel: ExcelExport::Custom,
        },
        convert,
    );
    registry.builtin(
        FunctionSpec {
            name: "PERCENT",
            aliases: &[],
            arity: Arity::Exact(1),
            category: Category::Units,
            signature: "PERCENT(value)",
            summary: "Marks a fraction as a percentage (0.15 displays as 15%).",
            units: "Percent (%).",
            excel: ExcelExport::Custom,
        },
        percent,
    );
}

/// Work out the unit a `CONVERT` target argument names.
fn target_unit(scope: &CallScope<'_>, target: &Expr) -> Result<Unit, EvalError> {
    let parse = |text: &str| {
        parse_unit(text, scope.library()).map_err(|_| EvalError::UnknownUnit(text.to_string()))
    };
    match target {
        Expr::NumberWithUnit { unit, .. } => parse(unit),
        Expr::CellRef { col, row } => {
            let addr = CellAddr::new(col.clone(), *row);
            match scope.context().cell(&addr)? {
                CellContent::Missing => Err(EvalError::CellNotFound(addr.to_string())),
                // A text cell names the unit; any other cell lends its own.
                CellContent::Text(text) => parse(text.as_str()),
                CellContent::Number(_, unit) => Ok(unit),
                CellContent::Empty | CellContent::Error(_) => Ok(Unit::dimensionless()),
            }
        }
        _ => Err(EvalError::InvalidOperation(
            "CONVERT target unit must be specified as '1 unit' (e.g., 1km) or a cell reference"
                .to_string(),
        )),
    }
}

fn convert(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?;
    let number = value.require_number(scope.name())?;
    let target = target_unit(scope, &args[1])?;

    let incompatible = || EvalError::IncompatibleUnits {
        operation: "CONVERT".to_string(),
        left: value.unit.to_string(),
        right: target.to_string(),
    };

    if !value.unit.is_compatible(&target) {
        return Err(incompatible());
    }
    if value.unit.is_equal(&target) {
        return Ok(EvalResult::new(number, target));
    }

    // Compound units first ($/quarter -> $/year), then simple units.
    let converted = convert_compound_unit(
        number,
        value.unit.canonical(),
        target.canonical(),
        scope.library(),
    )
    .or_else(|| {
        scope
            .library()
            .convert(number, value.unit.canonical(), target.canonical())
    })
    .ok_or_else(incompatible)?;

    Ok(EvalResult::new(converted, target))
}

fn percent(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?.require_number(scope.name())?;
    Ok(EvalResult::new(
        value,
        Unit::simple("%", BaseDimension::Custom("%".to_string())),
    ))
}
