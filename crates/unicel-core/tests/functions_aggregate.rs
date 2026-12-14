//! COUNTA and COUNTBLANK: counting cells whatever they hold.

use std::collections::HashMap;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::{parse_unit, UnitLibrary};

/// Cells held in a plain map; any other address is a cell that was never stored.
struct MapContext(HashMap<CellAddr, CellContent>);

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }
}

/// A cell from shorthand: "" is an empty cell, "12" a number, "600 cm" a
/// number with a unit, and anything else text.
fn content(input: &str) -> CellContent {
    let library = UnitLibrary::new();
    if input.is_empty() {
        return CellContent::Empty;
    }
    let (number, unit) = input.split_once(' ').unwrap_or((input, ""));
    match (number.parse::<f64>(), parse_unit(unit, &library)) {
        (Ok(number), Ok(unit)) => CellContent::Number(number, unit),
        _ => CellContent::Text(input.to_string()),
    }
}

/// A context whose columns are filled from row 1 downwards.
fn columns(columns: &[(&str, &[&str])]) -> MapContext {
    let mut cells = HashMap::new();
    for (column, values) in columns {
        for (index, value) in values.iter().enumerate() {
            cells.insert(CellAddr::new(*column, index + 1), content(value));
        }
    }
    MapContext(cells)
}

fn eval(context: &MapContext, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr =
        parse_formula(formula).unwrap_or_else(|e| panic!("{} did not parse: {}", formula, e));
    Evaluator::with_context(&library, context).eval(&expr)
}

/// The numeric result and its canonical unit ("" when dimensionless).
fn quantity(context: &MapContext, formula: &str) -> (f64, String) {
    let result = eval(context, formula).unwrap_or_else(|e| panic!("{} failed: {}", formula, e));
    let number = result
        .as_number()
        .unwrap_or_else(|| panic!("{} is not a number", formula));
    (number, result.unit.canonical().to_string())
}

/// The result of a formula that must be a plain, dimensionless number.
fn number(context: &MapContext, formula: &str) -> f64 {
    let (number, unit) = quantity(context, formula);
    assert_eq!(unit, "", "{} should be dimensionless", formula);
    number
}

#[track_caller]
fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-6 * expected.abs().max(1.0),
        "expected {}, got {}",
        expected,
        actual
    );
}

#[track_caller]
fn assert_quantity(actual: (f64, String), expected: f64, unit: &str) {
    assert_close(actual.0, expected);
    assert_eq!(actual.1, unit);
}

/// A1 number, A2 text, A3 never stored, A4 empty, A5 empty text, A6 error,
/// A7 a length.
fn mixed_column() -> MapContext {
    let mut context = columns(&[("A", &["1", "note", "", "", "", "", "5 m"])]);
    context.0.remove(&CellAddr::new("A", 3));
    context
        .0
        .insert(CellAddr::new("A", 5), CellContent::Text(String::new()));
    context.0.insert(
        CellAddr::new("A", 6),
        CellContent::Error("Division by zero".to_string()),
    );
    context
}

#[test]
fn counta_counts_every_cell_that_is_not_blank() {
    let context = mixed_column();
    // Number, text, empty text, error and length; as in Excel, a formula
    // result of "" and an error both count.
    assert_eq!(number(&context, "=COUNTA(A1:A7)"), 5.0);
    assert_eq!(number(&context, "=COUNTA(A3:A4)"), 0.0);
    assert_eq!(number(&context, "=COUNTA()"), 0.0);
}

#[test]
fn counta_counts_each_argument_that_is_not_a_range() {
    let context = mixed_column();
    assert_eq!(number(&context, "=COUNTA(A1:A7, 3, \"x\", 2m)"), 8.0);
    // A reference to a blank cell is still blank; one to a filled cell counts.
    assert_eq!(number(&context, "=COUNTA(A3, A4, A2)"), 1.0);
    assert_eq!(number(&context, "=COUNTA(A1:A2, A6:A7)"), 4.0);
}

#[test]
fn counta_ignores_units_and_returns_a_plain_count() {
    let context = columns(&[("A", &["5 m", "3 kg", "10 s"])]);
    assert_quantity(quantity(&context, "=COUNTA(A1:A3)"), 3.0, "");
}

#[test]
fn countblank_counts_missing_empty_and_empty_text_cells() {
    let context = mixed_column();
    assert_eq!(number(&context, "=COUNTBLANK(A1:A7)"), 3.0);
    assert_eq!(number(&context, "=COUNTBLANK(A1:A2)"), 0.0);
    // Cells beyond the stored data are blank too.
    assert_eq!(number(&context, "=COUNTBLANK(A7:B9)"), 5.0);
    assert_eq!(number(&context, "=COUNTBLANK(A3)"), 1.0);
    assert_eq!(number(&context, "=COUNTBLANK(A7)"), 0.0);
}

#[test]
fn countblank_and_counta_partition_a_range_except_for_empty_text() {
    let context = mixed_column();
    // A5 (empty text) is counted by both, exactly as Excel does.
    let filled = number(&context, "=COUNTA(A1:A7)");
    let blank = number(&context, "=COUNTBLANK(A1:A7)");
    assert_eq!(filled + blank, 8.0);
}

#[test]
fn countblank_takes_exactly_one_range() {
    let context = mixed_column();
    for formula in ["=COUNTBLANK()", "=COUNTBLANK(A1:A2, A3:A4)"] {
        assert!(
            matches!(eval(&context, formula), Err(EvalError::InvalidOperation(_))),
            "{}",
            formula
        );
    }
}
