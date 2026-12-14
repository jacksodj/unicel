//! SUMIF, COUNTIF, AVERAGEIF, their multi-criteria forms, MAXIFS and MINIFS,
//! and the criteria matcher they share.

use std::collections::HashMap;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::{parse_unit, BaseDimension, Unit, UnitLibrary};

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
    let unit = match unit {
        "%" => Ok(Unit::simple("%", BaseDimension::Custom("%".to_string()))),
        other => parse_unit(other, &library),
    };
    match (number.parse::<f64>(), unit) {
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

/// A: names (A5 empty), B: plain numbers, C: lengths with one mass (C5).
fn inventory() -> MapContext {
    columns(&[
        ("A", &["apple", "Banana", "apricot", "cherry", "", "what?"]),
        ("B", &["10", "20", "30", "40", "50", "60"]),
        ("C", &["2 m", "600 cm", "5 m", "1 km", "3 kg", "450 cm"]),
        ("D", &[">5m", "5 m", "", "a*"]),
    ])
}

fn is_invalid(context: &MapContext, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::InvalidOperation(_)))
}

#[test]
fn sumif_matches_excels_documented_example() {
    let context = columns(&[
        ("A", &["100000", "200000", "300000", "400000"]),
        ("B", &["7000", "14000", "21000", "28000"]),
    ]);
    assert_eq!(
        number(&context, "=SUMIF(A1:A4, \">160000\", B1:B4)"),
        63000.0
    );
    assert_eq!(number(&context, "=SUMIF(A1:A4, \">160000\")"), 900000.0);
    assert_eq!(number(&context, "=SUMIF(A1:A4, 300000, B1:B4)"), 21000.0);
    assert_eq!(
        number(&context, "=SUMIF(A1:A4, \">\" & A2, B1:B4)"),
        49000.0
    );
}

#[test]
fn number_criteria_support_every_operator() {
    let context = inventory();
    assert_eq!(number(&context, "=COUNTIF(B1:B6, 30)"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \"30\")"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \"=30\")"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \"<>30\")"), 5.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \">30\")"), 3.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \">=30\")"), 4.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \"<30\")"), 2.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \"<= 30\")"), 3.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \">2.5e1\")"), 4.0);
    // Text cells are never ordered against a number, but they are "not 30".
    assert_eq!(number(&context, "=COUNTIF(A1:A6, \">0\")"), 0.0);
    assert_eq!(number(&context, "=COUNTIF(A1:A6, \"<>30\")"), 6.0);
}

#[test]
fn text_criteria_ignore_case_and_support_wildcards() {
    let context = inventory();
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"APPLE\", B1:B6)"), 10.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"a*\", B1:B6)"), 40.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"*an*\", B1:B6)"), 20.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"?????\", B1:B6)"), 70.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"what~?\", B1:B6)"), 60.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"wha?~?\", B1:B6)"), 60.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"<>apple\", B1:B6)"), 200.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"<>a*\", B1:B6)"), 170.0);
    // "*" selects text cells only, not the empty A5.
    assert_eq!(number(&context, "=COUNTIF(A1:A6, \"*\")"), 5.0);
    // Ordered text comparison, as Excel does it.
    assert_eq!(number(&context, "=COUNTIF(A1:A6, \">b\")"), 3.0);
    // A wildcard criterion held in a cell.
    assert_eq!(number(&context, "=COUNTIF(A1:A6, D4)"), 2.0);
}

#[test]
fn empty_criteria_select_blank_cells() {
    let context = inventory();
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"\", B1:B6)"), 50.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"=\", B1:B6)"), 50.0);
    assert_eq!(number(&context, "=SUMIF(A1:A6, \"<>\", B1:B6)"), 160.0);
    // Cells that were never stored are blank as well.
    assert_eq!(number(&context, "=COUNTIF(A1:A9, \"\")"), 4.0);
}

#[test]
fn a_blank_criterion_cell_means_zero_as_in_excel() {
    let context = columns(&[("A", &["0", "1", "0", "x"])]);
    assert_eq!(number(&context, "=COUNTIF(A1:A4, B1)"), 2.0);
}

#[test]
fn criteria_with_a_unit_compare_across_scales() {
    let context = inventory();
    // 600 cm and 1 km exceed 5 m; the mass in C5 is simply not selected.
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \">5m\")"), 2.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \">=5m\")"), 3.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \"<=5 m\")"), 3.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \"<0.005 km\")"), 2.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \"=500cm\")"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, 5m)"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, 500cm)"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \">2kg\")"), 1.0);
    // Criteria read from cells: text with a unit, and a stored length.
    assert_eq!(number(&context, "=COUNTIF(C1:C6, D1)"), 2.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, D2)"), 1.0);
    // Plain numbers have no dimension, so a length criterion selects none.
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \">5m\")"), 0.0);
}

#[test]
fn not_equal_with_a_unit_is_the_complement_of_equal() {
    let context = inventory();
    // Everything but the 5 m cell, including the mass.
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \"<>5m\")"), 5.0);
    assert_eq!(number(&context, "=COUNTIF(A1:A6, \"<>5m\")"), 6.0);
}

#[test]
fn a_bare_number_criterion_compares_stored_numbers_whatever_the_unit() {
    let context = inventory();
    // Stored numbers are 2, 600, 5, 1, 3, 450.
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \">5\")"), 2.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, 3)"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(C1:C6, \"<=3\")"), 3.0);
}

#[test]
fn currency_and_percent_criteria_carry_their_unit() {
    let context = columns(&[
        ("A", &["5 USD", "20 USD", "7 m"]),
        ("B", &["0.25 %", "0.75 %", "0.75"]),
    ]);
    assert_eq!(number(&context, "=COUNTIF(A1:A3, \">6 USD\")"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(A1:A3, \">6\")"), 2.0);
    // 50% is the value 0.5 with the percent unit, as in a formula literal.
    assert_eq!(number(&context, "=COUNTIF(B1:B3, \">50%\")"), 1.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B3, \">0.5\")"), 2.0);
}

#[test]
fn sums_take_the_unit_of_the_first_selected_value() {
    let context = inventory();
    // 600 cm + 1 km, in the unit of the first match.
    assert_quantity(quantity(&context, "=SUMIF(C1:C6, \">5m\")"), 100600.0, "cm");
    assert_quantity(quantity(&context, "=SUMIF(C1:C6, \"<=5m\")"), 11.5, "m");
    assert_quantity(quantity(&context, "=SUMIF(C1:C6, 5m)"), 5.0, "m");
    // Criteria on lengths, sum over plain numbers.
    assert_eq!(number(&context, "=SUMIF(C1:C6, \">=5m\", B1:B6)"), 90.0);
    // Criteria on names, sum over lengths.
    assert_quantity(quantity(&context, "=SUMIF(A1:A6, \"a*\", C1:C6)"), 7.0, "m");
    assert_quantity(quantity(&context, "=SUMIF(C1:C6, \">1kg\")"), 3.0, "kg");
}

#[test]
fn multi_criteria_forms_require_every_criterion() {
    let context = inventory();
    assert_eq!(
        number(&context, "=SUMIFS(B1:B6, A1:A6, \"a*\", B1:B6, \">15\")"),
        30.0
    );
    assert_eq!(number(&context, "=SUMIFS(B1:B6, C1:C6, \">=5m\")"), 90.0);
    assert_eq!(
        number(&context, "=COUNTIFS(A1:A6, \"a*\", C1:C6, \"<3m\")"),
        1.0
    );
    assert_eq!(
        number(&context, "=COUNTIFS(B1:B6, \">=20\", B1:B6, \"<=40\")"),
        3.0
    );
    assert_eq!(number(&context, "=COUNTIFS(C1:C6, \">5m\")"), 2.0);
    assert_quantity(
        quantity(&context, "=SUMIFS(C1:C6, B1:B6, \">=20\", B1:B6, \"<=40\")"),
        101100.0,
        "cm",
    );
}

#[test]
fn averages_convert_to_the_first_selected_unit() {
    let context = inventory();
    assert_eq!(number(&context, "=AVERAGEIF(B1:B6, \">=40\")"), 50.0);
    assert_eq!(number(&context, "=AVERAGEIF(A1:A6, \"a*\", B1:B6)"), 20.0);
    // 2 m and 600 cm.
    assert_quantity(
        quantity(&context, "=AVERAGEIF(B1:B6, \"<=20\", C1:C6)"),
        4.0,
        "m",
    );
    assert_quantity(
        quantity(&context, "=AVERAGEIFS(C1:C6, B1:B6, \"<=20\")"),
        4.0,
        "m",
    );
    assert_quantity(
        quantity(
            &context,
            "=AVERAGEIFS(C1:C6, C1:C6, \">5m\", A1:A6, \"b*\")",
        ),
        600.0,
        "cm",
    );
}

#[test]
fn excel_documented_averageif_example() {
    let context = columns(&[
        ("A", &["100000", "200000", "300000", "400000"]),
        ("B", &["7000", "14000", "21000", "28000"]),
    ]);
    assert_eq!(number(&context, "=AVERAGEIF(B1:B4, \"<23000\")"), 14000.0);
    assert_eq!(
        number(&context, "=AVERAGEIF(A1:A4, \">250000\", B1:B4)"),
        24500.0
    );
    assert!(matches!(
        eval(&context, "=AVERAGEIF(A1:A4, \"<95000\")"),
        Err(EvalError::DivisionByZero)
    ));
}

#[test]
fn maxifs_and_minifs_pick_extremes_after_conversion() {
    let context = inventory();
    assert_eq!(number(&context, "=MAXIFS(B1:B6, A1:A6, \"a*\")"), 30.0);
    assert_eq!(number(&context, "=MINIFS(B1:B6, A1:A6, \"<>apple\")"), 20.0);
    // 2 m, 600 cm, 5 m: the largest is the 600 cm cell, reported in metres.
    assert_quantity(
        quantity(&context, "=MAXIFS(C1:C6, B1:B6, \"<=30\")"),
        6.0,
        "m",
    );
    // 600 cm, 5 m, 1 km: the smallest is 5 m, reported in centimetres.
    assert_quantity(
        quantity(&context, "=MINIFS(C1:C6, B1:B6, \">=20\", B1:B6, \"<=40\")"),
        500.0,
        "cm",
    );
}

#[test]
fn nothing_selected_gives_zero_or_a_division_error() {
    let context = inventory();
    assert_eq!(number(&context, "=SUMIF(B1:B6, \">100\")"), 0.0);
    assert_eq!(number(&context, "=SUMIFS(B1:B6, A1:A6, \"zebra\")"), 0.0);
    assert_eq!(number(&context, "=COUNTIF(B1:B6, \">100\")"), 0.0);
    assert_eq!(number(&context, "=MAXIFS(B1:B6, B1:B6, \">100\")"), 0.0);
    assert_eq!(number(&context, "=MINIFS(B1:B6, B1:B6, \">100\")"), 0.0);
    // The zero keeps the unit of the summed range, so it still adds to lengths.
    assert_quantity(quantity(&context, "=SUMIF(C1:C6, \">5km\")"), 0.0, "m");
    assert_quantity(quantity(&context, "=SUMIF(C1:C6, \">5km\") + 3m"), 3.0, "m");
    for formula in [
        "=AVERAGEIF(B1:B6, \">100\")",
        "=AVERAGEIFS(B1:B6, A1:A6, \"zebra\")",
        // The only selected cell of the average range is text.
        "=AVERAGEIF(B1:B6, 10, A1:A6)",
    ] {
        assert!(
            matches!(eval(&context, formula), Err(EvalError::DivisionByZero)),
            "{}",
            formula
        );
    }
}

#[test]
fn selected_cells_that_are_not_numbers_are_skipped() {
    let context = columns(&[("A", &["x", "x", "x", "y"]), ("B", &["1", "note", "", "8"])]);
    assert_eq!(number(&context, "=SUMIF(A1:A4, \"x\", B1:B4)"), 1.0);
    assert_eq!(number(&context, "=AVERAGEIF(A1:A4, \"x\", B1:B4)"), 1.0);
    assert_eq!(number(&context, "=MAXIFS(B1:B4, A1:A4, \"x\")"), 1.0);
}

#[test]
fn ranges_of_different_shapes_are_rejected() {
    let context = inventory();
    for formula in [
        "=SUMIF(A1:A6, \"a*\", B1:B5)",
        "=SUMIF(A1:A6, \"a*\", B1:C3)",
        "=AVERAGEIF(A1:A6, \"a*\", B1:B7)",
        "=SUMIFS(B1:B6, A1:A5, \"a*\")",
        "=SUMIFS(B1:B6, A1:A6, \"a*\", C1:C5, \">1m\")",
        "=COUNTIFS(A1:A6, \"a*\", B1:C3, \">1\")",
        "=AVERAGEIFS(B1:B6, A1:C2, \"a*\")",
        "=MAXIFS(B1:B6, A1:A2, \"a*\")",
        "=MINIFS(B1:B6, A2:A6, \"a*\")",
    ] {
        assert!(is_invalid(&context, formula), "{}", formula);
    }
}

#[test]
fn argument_counts_are_checked() {
    let context = inventory();
    for formula in [
        "=SUMIF(A1:A6)",
        "=COUNTIF(A1:A6)",
        "=COUNTIF(A1:A6, \"a*\", B1:B6)",
        "=SUMIFS(B1:B6, A1:A6)",
        // A criteria range without its criterion.
        "=SUMIFS(B1:B6, A1:A6, \"a*\", C1:C6)",
        "=COUNTIFS(A1:A6, \"a*\", C1:C6)",
        "=AVERAGEIFS(B1:B6, A1:A6, \"a*\", C1:C6)",
        "=MAXIFS(B1:B6, A1:A6, \"a*\", C1:C6)",
        "=MINIFS(B1:B6)",
    ] {
        assert!(is_invalid(&context, formula), "{}", formula);
    }
}
