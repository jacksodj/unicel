//! Incompatible units fail soft, as the user guide promises:
//! the operation is still performed, the result is dimensionless, and the
//! cell carries a warning.

use unicel_lib::core::cell::Cell;
use unicel_lib::core::formula::{parse_formula, EvalError, EvalResult, Evaluator};
use unicel_lib::core::table::{CellAddr, Sheet};
use unicel_lib::core::units::{BaseDimension, Unit, UnitLibrary};

fn eval(formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr = parse_formula(formula).expect("formula parses");
    Evaluator::new(&library).eval(&expr)
}

fn soft(formula: &str, expected: f64) -> String {
    let result = eval(formula).unwrap_or_else(|e| panic!("{formula} failed: {e}"));
    assert_eq!(result.as_number(), Some(expected), "{formula}");
    assert!(
        result.unit.is_dimensionless(),
        "{formula} -> {}",
        result.unit
    );
    result
        .warning
        .unwrap_or_else(|| panic!("{formula} should warn"))
}

#[test]
fn user_guide_examples_warn_and_calculate() {
    assert!(soft("=5m + 10s", 15.0).contains("Incompatible units"));
    soft("=100kg + 50USD", 150.0);
    soft("=32F + 100m", 132.0);
}

#[test]
fn subtraction_fails_soft_too() {
    let warning = soft("=10m - 4s", 6.0);
    assert!(warning.contains("subtract"), "{warning}");
}

#[test]
fn a_unit_plus_a_plain_number_fails_soft() {
    let warning = soft("=5m + 3", 8.0);
    assert!(warning.contains("a plain number"), "{warning}");
    soft("=3 - 5m", -2.0);
}

#[test]
fn compatible_units_do_not_warn() {
    for formula in ["=5ft + 3in", "=100m + 50m", "=1 + 2", "=10USD + 5EUR"] {
        let result = eval(formula).unwrap();
        assert_eq!(result.warning, None, "{formula}");
        assert!(!result.unit.is_dimensionless() || formula == "=1 + 2");
    }
}

#[test]
fn the_warning_survives_later_arithmetic() {
    // The mismatch is inside; what is computed from it must still be flagged.
    let result = eval("=(5m + 10s) * 2").unwrap();
    assert_eq!(result.as_number(), Some(30.0));
    assert!(result.warning.is_some());

    let result = eval("=ROUND((5m + 10s) / 4, 1)").unwrap();
    assert_eq!(result.as_number(), Some(3.8));
    assert!(result.warning.is_some());

    let result = eval("=IF((5m + 10s) > 1, \"big\", \"small\")").unwrap();
    assert_eq!(result.as_text(), Some("big"));
    assert!(result.warning.is_some());
}

#[test]
fn an_untaken_branch_does_not_warn() {
    let result = eval("=IF(1 > 2, 5m + 10s, 7m)").unwrap();
    assert_eq!(result.as_number(), Some(7.0));
    assert_eq!(result.warning, None);
}

#[test]
fn warnings_do_not_leak_between_evaluations() {
    let library = UnitLibrary::new();
    let evaluator = Evaluator::new(&library);
    let mixed = parse_formula("=5m + 10s").unwrap();
    let clean = parse_formula("=5m + 10m").unwrap();
    assert!(evaluator.eval(&mixed).unwrap().warning.is_some());
    assert_eq!(evaluator.eval(&clean).unwrap().warning, None);
}

#[test]
fn a_repeated_mismatch_is_reported_once() {
    let warning = soft("=(5m + 10s) + (5m + 10s)", 30.0);
    assert_eq!(
        warning.matches("Incompatible units").count(),
        1,
        "{warning}"
    );
}

#[test]
fn aggregates_fail_soft_over_mixed_dimensions() {
    assert!(soft("=SUM(5m, 10s)", 15.0).contains("SUM"));
    soft("=AVERAGE(5m, 10s, 3kg)", 6.0);
    soft("=MAX(5m, 10s)", 10.0);
    soft("=MIN(5m, 10s)", 5.0);

    // Same dimension: converted, in the first value's unit, no warning.
    let result = eval("=SUM(1m, 50cm)").unwrap();
    assert_eq!(result.as_number(), Some(1.5));
    assert_eq!(result.unit.canonical(), "m");
    assert_eq!(result.warning, None);
}

#[test]
fn comparing_incompatible_units_is_still_an_error() {
    // There is no number to fall back on for "is 5 m more than 10 s?".
    assert!(matches!(
        eval("=5m > 10s"),
        Err(EvalError::IncompatibleUnits { .. })
    ));
}

fn sheet_with(a1: Cell, a2: Cell, formula: &str) -> Sheet {
    let mut sheet = Sheet::new();
    sheet.set(CellAddr::new("A", 1), a1).unwrap();
    sheet.set(CellAddr::new("A", 2), a2).unwrap();
    sheet
        .set(CellAddr::new("A", 3), Cell::with_formula(formula))
        .unwrap();
    sheet
        .recalculate(&[CellAddr::new("A", 1), CellAddr::new("A", 2)])
        .unwrap();
    sheet
}

#[test]
fn a_sheet_cell_shows_the_value_and_the_warning() {
    let metres = Cell::new(5.0, Unit::simple("m", BaseDimension::Length));
    let seconds = Cell::new(10.0, Unit::simple("s", BaseDimension::Time));

    for formula in ["=A1 + A2", "=SUM(A1:A2)"] {
        let sheet = sheet_with(metres.clone(), seconds.clone(), formula);
        let cell = sheet.get(&CellAddr::new("A", 3)).unwrap();
        assert!(!cell.is_error(), "{formula}");
        assert_eq!(cell.as_number(), Some(15.0), "{formula}");
        assert!(cell.storage_unit().is_dimensionless(), "{formula}");
        assert!(cell.has_warning(), "{formula}");
    }
}

#[test]
fn fixing_the_inputs_clears_the_warning() {
    let metres = Cell::new(5.0, Unit::simple("m", BaseDimension::Length));
    let seconds = Cell::new(10.0, Unit::simple("s", BaseDimension::Time));
    let mut sheet = sheet_with(metres.clone(), seconds, "=A1 + A2");
    assert!(sheet.get(&CellAddr::new("A", 3)).unwrap().has_warning());

    sheet.set(CellAddr::new("A", 2), metres).unwrap();
    sheet.recalculate(&[CellAddr::new("A", 2)]).unwrap();

    let cell = sheet.get(&CellAddr::new("A", 3)).unwrap();
    assert_eq!(cell.as_number(), Some(10.0));
    assert_eq!(cell.storage_unit().canonical(), "m");
    assert!(!cell.has_warning());
}

#[test]
fn an_error_keeps_its_kind_in_the_cells_that_refer_to_it() {
    let mut sheet = Sheet::new();
    let formulas = [
        ("A", 1, "=1/0"),
        ("A", 2, "=NA()"),
        ("B", 1, "=A1 + 1"),
        ("B", 2, "=A2 + 1"),
        ("C", 1, "=IFNA(B1, \"caught\")"),
        ("C", 2, "=IFNA(B2, \"caught\")"),
        ("D", 1, "=ISERR(B1)"),
        ("D", 2, "=ISNA(B2)"),
    ];
    let mut addresses = Vec::new();
    for (col, row, formula) in formulas {
        let addr = CellAddr::new(col, row);
        sheet
            .set(addr.clone(), Cell::with_formula(formula))
            .unwrap();
        addresses.push(addr);
    }
    sheet.recalculate(&addresses).unwrap();
    let cell = |col: &str, row: usize| sheet.get(&CellAddr::new(col, row)).unwrap();

    // Division by zero travels as #DIV/0!, not-available as #N/A.
    assert_eq!(cell("A", 1).error_code(), Some("#DIV/0!"));
    assert_eq!(cell("B", 1).error_code(), Some("#DIV/0!"));
    assert_eq!(cell("A", 2).error_code(), Some("#N/A"));
    assert_eq!(cell("B", 2).error_code(), Some("#N/A"));

    // IFNA catches only the #N/A chain.
    assert_eq!(cell("C", 1).error_code(), Some("#DIV/0!"));
    assert_eq!(cell("C", 2).as_text(), Some("caught"));
    assert_eq!(cell("D", 1).as_number(), Some(1.0));
    assert_eq!(cell("D", 2).as_number(), Some(1.0));
}

#[test]
fn every_error_kind_travels_and_lookups_keep_it() {
    let mut sheet = Sheet::new();
    let formulas = [
        ("A", 1, "=NO_SUCH_FUNCTION(1)"),
        ("A", 2, "=NA()"),
        ("A", 3, "=1 + #REF!"),
        ("B", 1, "=A1"),
        ("B", 2, "=IFNA(INDEX(A2:A2, 1), 7)"),
        ("B", 3, "=A3 * 2"),
        ("C", 2, "=ISNA(INDEX(A2:A2, 1))"),
        ("C", 3, "=IFNA(INDEX(A1:A1, 1), 7)"),
    ];
    let mut addresses = Vec::new();
    for (col, row, formula) in formulas {
        let addr = CellAddr::new(col, row);
        sheet
            .set(addr.clone(), Cell::with_formula(formula))
            .unwrap();
        addresses.push(addr);
    }
    sheet.recalculate(&addresses).unwrap();
    let cell = |col: &str, row: usize| sheet.get(&CellAddr::new(col, row)).unwrap();

    // #NAME? and #REF! travel like #N/A and #DIV/0!.
    assert_eq!(cell("A", 1).error_code(), Some("#NAME?"));
    assert_eq!(cell("B", 1).error_code(), Some("#NAME?"));
    assert_eq!(cell("A", 3).error_code(), Some("#REF!"));
    assert_eq!(cell("B", 3).error_code(), Some("#REF!"));

    // A lookup that lands on a #N/A cell is #N/A, so IFNA and ISNA see it;
    // one that lands on another error is not caught by IFNA.
    assert_eq!(cell("B", 2).as_number(), Some(7.0));
    assert_eq!(cell("C", 2).as_number(), Some(1.0));
    assert_eq!(cell("C", 3).error_code(), Some("#NAME?"));
}
