//! Contract tests for the formula engine's extension points: the evaluation
//! context, the function registry, and the sheet's dependency tracking.

use std::collections::HashMap;
use unicel_lib::core::cell::{Cell, CellValue};
use unicel_lib::core::formula::{
    parse_formula, Arity, Category, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
    ExcelExport, FunctionRegistry, FunctionSpec,
};
use unicel_lib::core::table::{CellAddr, Sheet};
use unicel_lib::core::units::{BaseDimension, Unit, UnitLibrary};

/// A context backed by a plain map: proves the evaluator needs no `Sheet`.
struct MapContext(HashMap<CellAddr, CellContent>);

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        match name {
            "rate" => Ok(EvalResult::scalar(0.5)),
            _ => Err(EvalError::NamedRefNotFound(name.to_string())),
        }
    }
}

fn metres(value: f64) -> CellContent {
    CellContent::Number(value, Unit::simple("m", BaseDimension::Length))
}

fn eval_with(context: &dyn EvalContext, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr = parse_formula(formula).expect("formula parses");
    Evaluator::with_context(&library, context).eval(&expr)
}

#[test]
fn evaluator_reads_cells_and_names_through_any_context() {
    let context = MapContext(HashMap::from([
        (CellAddr::new("A", 1), metres(10.0)),
        (CellAddr::new("A", 2), metres(30.0)),
    ]));

    let sum = eval_with(&context, "=SUM(A1:A2) * rate").unwrap();
    assert_eq!(sum.as_number(), Some(20.0));
    assert_eq!(sum.unit.canonical(), "m");
}

#[test]
fn ranges_cover_rectangles_and_skip_non_numeric_cells() {
    let context = MapContext(HashMap::from([
        (CellAddr::new("A", 1), metres(1.0)),
        (CellAddr::new("B", 1), metres(2.0)),
        (CellAddr::new("A", 2), CellContent::Text("note".to_string())),
        (CellAddr::new("B", 2), metres(4.0)),
        (CellAddr::new("C", 2), metres(100.0)),
    ]));

    let sum = eval_with(&context, "=SUM(A1:B2)").unwrap();
    assert_eq!(sum.as_number(), Some(7.0));

    let count = eval_with(&context, "=COUNT(A1:B2)").unwrap();
    assert_eq!(count.as_number(), Some(3.0));
}

#[test]
fn standalone_evaluator_has_the_full_function_set() {
    let library = UnitLibrary::new();
    let evaluator = Evaluator::new(&library);

    let expr = parse_formula("=IF(GT(5m, 200cm), MAX(1, 2, 3), 0)").unwrap();
    assert_eq!(evaluator.eval(&expr).unwrap().as_number(), Some(3.0));

    let expr = parse_formula("=A1 + 1").unwrap();
    assert!(matches!(
        evaluator.eval(&expr),
        Err(EvalError::CellNotFound(_))
    ));
}

#[test]
fn text_arguments_are_errors_not_panics() {
    let library = UnitLibrary::new();
    let evaluator = Evaluator::new(&library);

    for formula in [
        "=ABS(\"x\")",
        "=ROUND(\"x\")",
        "=SQRT(\"x\")",
        "=MIN(\"x\", 1)",
        "=IF(\"x\", 1, 2)",
        "=NOT(\"x\")",
        "=MOD(\"x\", 2)",
        "=SIGN(\"x\")",
        "=POWER(\"x\", 2)",
        "=PERCENT(\"x\")",
        "=GT(\"x\", 1)",
    ] {
        let expr = parse_formula(formula).unwrap();
        assert!(
            matches!(evaluator.eval(&expr), Err(EvalError::InvalidOperation(_))),
            "{} should be an InvalidOperation error",
            formula
        );
    }
}

#[test]
fn argument_counts_are_checked_against_the_spec() {
    let library = UnitLibrary::new();
    let evaluator = Evaluator::new(&library);

    let expr = parse_formula("=POWER(2)").unwrap();
    let message = evaluator.eval(&expr).unwrap_err().to_string();
    assert!(message.contains("POWER requires exactly 2 arguments"));
    assert!(message.contains("POWER(base, exponent)"));

    let expr = parse_formula("=NOSUCH(1)").unwrap();
    assert!(matches!(
        evaluator.eval(&expr),
        Err(EvalError::FunctionNotImplemented(_))
    ));
}

#[test]
fn a_registry_can_be_extended_without_touching_the_evaluator() {
    let mut registry = FunctionRegistry::standard().clone();
    registry.builtin(
        FunctionSpec {
            name: "DOUBLE",
            aliases: &["TWICE"],
            arity: Arity::Exact(1),
            category: Category::Math,
            signature: "DOUBLE(value)",
            summary: "Twice the value.",
            units: "Same unit as the argument.",
            excel: ExcelExport::ValueOnly,
        },
        |scope, args| {
            let value = scope.number(&args[0])?;
            Ok(EvalResult::new(
                value.require_number("DOUBLE")? * 2.0,
                value.unit,
            ))
        },
    );

    let library = UnitLibrary::new();
    let evaluator = Evaluator::new(&library).with_functions(&registry);

    let result = evaluator
        .eval(&parse_formula("=TWICE(21kg)").unwrap())
        .unwrap();
    assert_eq!(result.as_number(), Some(42.0));
    assert_eq!(result.unit.canonical(), "kg");

    // The shared standard registry is untouched.
    assert!(!FunctionRegistry::standard().contains("DOUBLE"));
}

#[test]
fn changing_a_cell_inside_a_range_recalculates_the_formula() {
    let metre = || Unit::simple("m", BaseDimension::Length);
    let mut sheet = Sheet::new();
    for row in 1..=3 {
        sheet
            .set(CellAddr::new("A", row), Cell::new(row as f64, metre()))
            .unwrap();
    }
    let total = CellAddr::new("B", 1);
    sheet
        .set(total.clone(), Cell::with_formula("=SUM(A1:A3)"))
        .unwrap();
    sheet.recalculate(std::slice::from_ref(&total)).unwrap();
    assert_eq!(sheet.get(&total).unwrap().value(), &CellValue::Number(6.0));

    // A2 is neither corner of the range.
    let middle = CellAddr::new("A", 2);
    sheet.set(middle.clone(), Cell::new(20.0, metre())).unwrap();
    sheet.recalculate(std::slice::from_ref(&middle)).unwrap();
    assert_eq!(sheet.get(&total).unwrap().value(), &CellValue::Number(24.0));
}

#[test]
fn compatibility_ignores_the_order_of_compound_parts() {
    let a = Unit::compound(
        "m*s",
        vec![(BaseDimension::Length, 1), (BaseDimension::Time, 1)],
        vec![],
    );
    let b = Unit::compound(
        "s*m",
        vec![(BaseDimension::Time, 1), (BaseDimension::Length, 1)],
        vec![],
    );
    assert!(a.is_compatible(&b));

    let squared = Unit::compound("m^2", vec![(BaseDimension::Length, 2)], vec![]);
    let twice = Unit::compound(
        "m*m",
        vec![(BaseDimension::Length, 1), (BaseDimension::Length, 1)],
        vec![],
    );
    assert!(squared.is_compatible(&twice));

    let cancelled = Unit::compound(
        "m/m",
        vec![(BaseDimension::Length, 1)],
        vec![(BaseDimension::Length, 1)],
    );
    assert!(cancelled.is_compatible(&Unit::dimensionless()));
    assert!(!a.is_compatible(&squared));
}
