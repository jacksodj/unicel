//! Functions that exist because values carry units.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::address::CellAddr;
use crate::core::formula::ast::Expr;
use crate::core::formula::context::CellContent;
use crate::core::formula::value::{EvalError, EvalResult};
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
    let from_cell = |content: CellContent, addr: &CellAddr| match content {
        CellContent::Missing => Err(EvalError::CellNotFound(addr.to_string())),
        // A text cell names the unit; any other cell lends its own.
        CellContent::Text(text) => parse(text.as_str()),
        CellContent::Number(_, unit) => Ok(unit),
        CellContent::Empty | CellContent::Error(_) | CellContent::Boolean(_) => {
            Ok(Unit::dimensionless())
        }
    };
    match target {
        Expr::NumberWithUnit { unit, .. } => parse(unit),
        Expr::CellRef { col, row } => {
            let addr = CellAddr::new(col.clone(), *row);
            from_cell(scope.context().cell(&addr)?, &addr)
        }
        Expr::SheetRef { sheet, reference } => match reference.as_ref() {
            Expr::CellRef { col, row } => {
                let addr = CellAddr::new(col.clone(), *row);
                from_cell(scope.context().sheet_cell(sheet, &addr)?, &addr)
            }
            _ => Err(EvalError::InvalidOperation(
                "CONVERT target unit must be a single cell".to_string(),
            )),
        },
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

    // The conversion service formulas use; any reason it cannot convert
    // (different dimensions, no known factor) is an error here.
    let converted = scope
        .arithmetic()
        .converter()
        .convert_unit(number, &value.unit, &target)
        .map_err(|_| incompatible())?;

    Ok(EvalResult::new(converted, target))
}

fn percent(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?.require_number(scope.name())?;
    Ok(EvalResult::new(
        value,
        Unit::simple("%", BaseDimension::Custom("%".to_string())),
    ))
}
