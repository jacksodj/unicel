//! Statistical functions: order statistics, dispersion, and linear fits.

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

/// Excel's documented sample for the standard deviation and variance pages.
fn strengths() -> MapContext {
    columns(&[(
        "A",
        &[
            "1345", "1301", "1368", "1322", "1310", "1370", "1318", "1350", "1303", "1299",
        ],
    )])
}

/// A: lengths in mixed scales with a note; B: times; C: lengths for a fit.
fn lengths() -> MapContext {
    columns(&[
        ("A", &["1 m", "250 cm", "note", "2 m", "50 cm"]),
        ("B", &["1 s", "2 s", "3 s", "skip", "5 s"]),
        ("C", &["2 m", "4 m", "600 cm", "9 m", "10 m"]),
    ])
}

fn is_invalid(context: &MapContext, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::InvalidOperation(_)))
}

fn is_not_available(context: &MapContext, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::NotAvailable(_)))
}

fn is_division_by_zero(context: &MapContext, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::DivisionByZero))
}

#[test]
fn mode_returns_the_most_frequent_number() {
    let context = columns(&[("A", &["5.6", "4", "4", "3", "2", "4"])]);
    assert_eq!(number(&context, "=MODE(A1:A6)"), 4.0);
    assert_eq!(number(&context, "=MODE.SNGL(A1:A6)"), 4.0);
    // On a tie the value that appears first wins, as in Excel.
    assert_eq!(number(&context, "=MODE(1, 2, 2, 1)"), 1.0);
    assert_eq!(number(&context, "=MODE(3, 2, 2, 3, 1)"), 3.0);
}

#[test]
fn mode_without_a_repeat_is_not_available() {
    let context = columns(&[("A", &["1", "2", "3"])]);
    assert!(is_not_available(&context, "=MODE(A1:A3)"));
    assert!(is_not_available(&context, "=MODE(B1:B3)"));
    assert!(is_invalid(&context, "=MODE(\"x\", 1)"));
}

#[test]
fn mode_counts_equal_lengths_in_different_scales_together() {
    let context = columns(&[("A", &["3 m", "1 m", "100 cm", "2 m"])]);
    assert_quantity(quantity(&context, "=MODE(A1:A4)"), 1.0, "m");
}

#[test]
fn sample_and_population_deviation_match_excel() {
    let context = strengths();
    assert_close(number(&context, "=STDEV.S(A1:A10)"), 27.46391572);
    assert_close(number(&context, "=STDEV(A1:A10)"), 27.46391572);
    assert_close(number(&context, "=STDEV.P(A1:A10)"), 26.05455814);
    assert_close(number(&context, "=STDEVP(A1:A10)"), 26.05455814);
    assert_close(number(&context, "=VAR.S(A1:A10)"), 754.2666667);
    assert_close(number(&context, "=VAR(A1:A10)"), 754.2666667);
    assert_close(number(&context, "=VAR.P(A1:A10)"), 678.84);
    assert_close(number(&context, "=VARP(A1:A10)"), 678.84);
}

#[test]
fn population_forms_accept_a_single_value_and_reject_none() {
    let context = strengths();
    assert_eq!(number(&context, "=STDEV.P(7)"), 0.0);
    assert_eq!(number(&context, "=VAR.P(7)"), 0.0);
    assert!(is_invalid(&context, "=STDEV.P(B1:B3)"));
    assert!(is_invalid(&context, "=VAR.P(B1:B3)"));
    assert!(is_invalid(&context, "=STDEV.P(\"x\")"));
    // The sample forms still need two values.
    assert!(is_invalid(&context, "=STDEV.S(7)"));
    assert!(is_invalid(&context, "=VAR.S(7)"));
}

#[test]
fn deviation_keeps_the_unit_and_variance_squares_it() {
    // 1 m, 2.5 m, 2 m, 0.5 m: mean 1.5, population variance 0.625.
    let context = lengths();
    assert_quantity(quantity(&context, "=STDEV.P(A1:A5)"), 0.625_f64.sqrt(), "m");
    let (variance, unit) = quantity(&context, "=VAR.P(A1:A5)");
    assert_close(variance, 0.625);
    let (_, squared) = quantity(&context, "=1m * 1m");
    assert_eq!(unit, squared);
    let (sample, sample_unit) = quantity(&context, "=VAR.S(A1:A5)");
    assert_close(sample, 2.5 / 3.0);
    assert_eq!(sample_unit, squared);
}

#[test]
fn large_and_small_match_excel() {
    let context = columns(&[
        ("A", &["3", "4", "5", "2", "3", "4", "5", "6", "4", "7"]),
        ("B", &["1", "4", "8", "3", "7", "12", "54", "8", "23"]),
    ]);
    assert_eq!(number(&context, "=LARGE(A1:A10, 3)"), 5.0);
    assert_eq!(number(&context, "=LARGE(A1:A10, 7)"), 4.0);
    assert_eq!(number(&context, "=LARGE(A1:A10, 1)"), 7.0);
    assert_eq!(number(&context, "=LARGE(A1:A10, 10)"), 2.0);
    assert_eq!(number(&context, "=SMALL(B1:B9, 2)"), 3.0);
    assert_eq!(number(&context, "=SMALL(B1:B9, 1)"), 1.0);
    assert_eq!(number(&context, "=SMALL(B1:B9, 9)"), 54.0);
    assert_eq!(number(&context, "=SMALL(A1:B5, 1)"), 1.0);
}

#[test]
fn large_and_small_convert_to_the_first_unit_and_check_k() {
    let context = lengths();
    assert_quantity(quantity(&context, "=LARGE(A1:A5, 1)"), 2.5, "m");
    assert_quantity(quantity(&context, "=LARGE(A1:A5, 2)"), 2.0, "m");
    assert_quantity(quantity(&context, "=SMALL(A1:A5, 1)"), 0.5, "m");
    assert_quantity(quantity(&context, "=SMALL(A2:A5, 1)"), 50.0, "cm");
    for formula in [
        "=LARGE(A1:A5, 0)",
        "=LARGE(A1:A5, 5)",
        "=SMALL(A1:A5, -1)",
        "=SMALL(A1:A5, 1.5)",
        // k is a position: a unit there is an error.
        "=LARGE(A1:A5, 1m)",
        "=SMALL(A1:A5, \"x\")",
        "=LARGE(D1:D5, 1)",
    ] {
        assert!(is_invalid(&context, formula), "{}", formula);
    }
}

#[test]
fn rank_matches_excel_including_ties() {
    let context = columns(&[("A", &["7", "3.5", "3.5", "1", "2"])]);
    assert_eq!(number(&context, "=RANK(A2, A1:A5, 1)"), 3.0);
    assert_eq!(number(&context, "=RANK(A1, A1:A5, 1)"), 5.0);
    assert_eq!(number(&context, "=RANK(3.5, A1:A5)"), 2.0);
    assert_eq!(number(&context, "=RANK(3.5, A1:A5, 0)"), 2.0);
    assert_eq!(number(&context, "=RANK(2, A1:A5)"), 4.0);
    assert_eq!(number(&context, "=RANK(1, A1:A5)"), 5.0);
    assert_eq!(number(&context, "=RANK.EQ(7, A1:A5)"), 1.0);
    assert!(is_not_available(&context, "=RANK(4, A1:A5)"));
    assert!(is_not_available(&context, "=RANK(4, B1:B5)"));
    assert!(is_invalid(&context, "=RANK(\"x\", A1:A5)"));
    assert!(is_invalid(&context, "=RANK(7, A1:A5, 1m)"));
}

#[test]
fn rank_converts_the_value_to_the_ranges_unit() {
    let context = lengths();
    assert_quantity(quantity(&context, "=RANK(250cm, A1:A5)"), 1.0, "");
    assert_eq!(number(&context, "=RANK(0.002km, A1:A5)"), 2.0);
    assert_eq!(number(&context, "=RANK(A5, A1:A5)"), 4.0);
    assert_eq!(number(&context, "=RANK(A5, A1:A5, 1)"), 1.0);
    assert!(is_not_available(&context, "=RANK(3m, A1:A5)"));
    // A mass has no rank among lengths.
    assert!(matches!(
        eval(&context, "=RANK(5kg, A1:A5)"),
        Err(EvalError::IncompatibleUnits { .. })
    ));
}

#[test]
fn percentile_interpolates_as_excel_does() {
    let context = columns(&[("A", &["1", "2", "3", "4"]), ("B", &["4", "1", "3", "2"])]);
    assert_close(number(&context, "=PERCENTILE(A1:A4, 0.3)"), 1.9);
    assert_close(number(&context, "=PERCENTILE.INC(B1:B4, 0.3)"), 1.9);
    assert_eq!(number(&context, "=PERCENTILE(A1:A4, 0)"), 1.0);
    assert_eq!(number(&context, "=PERCENTILE(A1:A4, 1)"), 4.0);
    assert_eq!(number(&context, "=PERCENTILE(A1:A4, 0.5)"), 2.5);
    assert_close(number(&context, "=PERCENTILE(A1:A4, 0.9)"), 3.7);
    assert_eq!(number(&context, "=PERCENTILE(A1:A1, 0.4)"), 1.0);
    // A percentage is a natural way to write k.
    assert_close(number(&context, "=PERCENTILE(A1:A4, 30%)"), 1.9);
    for formula in [
        "=PERCENTILE(A1:A4, 1.1)",
        "=PERCENTILE(A1:A4, -0.1)",
        "=PERCENTILE(A1:A4, 0.5m)",
        "=PERCENTILE(A1:A4, \"x\")",
        "=PERCENTILE(C1:C4, 0.5)",
    ] {
        assert!(is_invalid(&context, formula), "{}", formula);
    }
}

#[test]
fn quartile_matches_excel() {
    let context = columns(&[("A", &["1", "2", "4", "7", "8", "9", "10", "12"])]);
    assert_eq!(number(&context, "=QUARTILE(A1:A8, 1)"), 3.5);
    assert_eq!(number(&context, "=QUARTILE.INC(A1:A8, 1)"), 3.5);
    assert_eq!(number(&context, "=QUARTILE(A1:A8, 0)"), 1.0);
    assert_eq!(number(&context, "=QUARTILE(A1:A8, 2)"), 7.5);
    assert_eq!(number(&context, "=QUARTILE(A1:A8, 3)"), 9.25);
    assert_eq!(number(&context, "=QUARTILE(A1:A8, 4)"), 12.0);
    assert_eq!(
        number(&context, "=QUARTILE(A1:A8, 2)"),
        number(&context, "=MEDIAN(A1:A8)")
    );
    for formula in [
        "=QUARTILE(A1:A8, 5)",
        "=QUARTILE(A1:A8, -1)",
        "=QUARTILE(A1:A8, 1.5)",
        "=QUARTILE(A1:A8, 1m)",
        "=QUARTILE(B1:B8, 1)",
    ] {
        assert!(is_invalid(&context, formula), "{}", formula);
    }
}

#[test]
fn percentile_and_quartile_convert_to_the_first_unit() {
    // Sorted in metres: 0.5, 1, 2, 2.5.
    let context = lengths();
    assert_quantity(quantity(&context, "=PERCENTILE(A1:A5, 0.5)"), 1.5, "m");
    assert_quantity(quantity(&context, "=PERCENTILE(A1:A5, 0.9)"), 2.35, "m");
    assert_quantity(quantity(&context, "=QUARTILE(A1:A5, 1)"), 0.875, "m");
    assert_quantity(quantity(&context, "=QUARTILE(A2:A5, 4)"), 250.0, "cm");
}

#[test]
fn geomean_matches_excel_and_needs_positive_numbers() {
    let context = columns(&[("A", &["4", "5", "8", "7", "11", "4", "3"])]);
    assert_close(number(&context, "=GEOMEAN(A1:A7)"), 5.476986970);
    assert_close(number(&context, "=GEOMEAN(2, 8)"), 4.0);
    assert_quantity(quantity(&context, "=GEOMEAN(2m, 800cm)"), 4.0, "m");
    for formula in [
        "=GEOMEAN(A1:A7, 0)",
        "=GEOMEAN(4, -1)",
        "=GEOMEAN(B1:B7)",
        "=GEOMEAN(\"x\")",
    ] {
        assert!(is_invalid(&context, formula), "{}", formula);
    }
}

#[test]
fn correl_matches_excel() {
    let context = columns(&[
        ("A", &["3", "2", "4", "5", "6"]),
        ("B", &["9", "7", "12", "15", "17"]),
        ("C", &["5", "5", "5", "5", "5"]),
    ]);
    assert_close(number(&context, "=CORREL(A1:A5, B1:B5)"), 0.997054486);
    assert_close(number(&context, "=CORREL(B1:B5, A1:A5)"), 0.997054486);
    assert_close(number(&context, "=CORREL(A1:A5, A1:A5)"), 1.0);
    // No spread in one series, or a single point: #DIV/0!.
    assert!(is_division_by_zero(&context, "=CORREL(A1:A5, C1:C5)"));
    assert!(is_division_by_zero(&context, "=CORREL(A1:A1, B1:B1)"));
    assert!(is_division_by_zero(&context, "=CORREL(D1:D5, E1:E5)"));
    assert!(is_not_available(&context, "=CORREL(A1:A5, B1:B4)"));
}

#[test]
fn slope_intercept_and_forecast_match_excel() {
    let context = columns(&[
        ("A", &["2", "3", "9", "1", "8", "7", "5"]),
        ("B", &["6", "5", "11", "7", "5", "4", "4"]),
        ("C", &["6", "7", "9", "15", "21"]),
        ("D", &["20", "28", "31", "38", "40"]),
    ]);
    assert_close(number(&context, "=SLOPE(A1:A7, B1:B7)"), 0.305555556);
    assert_close(number(&context, "=INTERCEPT(A1:A5, B1:B5)"), 0.048387097);
    assert_close(number(&context, "=FORECAST(30, C1:C5, D1:D5)"), 10.607253);
    assert_close(
        number(&context, "=FORECAST.LINEAR(30, C1:C5, D1:D5)"),
        10.607253,
    );
    // The fitted line passes through INTERCEPT at x = 0.
    assert_close(
        number(&context, "=FORECAST(0, C1:C5, D1:D5)"),
        number(&context, "=INTERCEPT(C1:C5, D1:D5)"),
    );
}

#[test]
fn fits_fail_as_excel_does() {
    let context = columns(&[
        ("A", &["1", "2", "3"]),
        ("B", &["4", "4", "4"]),
        ("C", &["x", "y", "z"]),
    ]);
    for formula in [
        // Every x is the same: the line is vertical.
        "=SLOPE(A1:A3, B1:B3)",
        "=INTERCEPT(A1:A3, B1:B3)",
        "=FORECAST(1, A1:A3, B1:B3)",
        // No numeric pairs at all.
        "=SLOPE(A1:A3, C1:C3)",
        "=FORECAST(1, D1:D3, A1:A3)",
        // One point does not determine a line.
        "=SLOPE(A1:A1, B1:B1)",
    ] {
        assert!(is_division_by_zero(&context, formula), "{}", formula);
    }
    for formula in [
        "=SLOPE(A1:A3, B1:B2)",
        "=INTERCEPT(A1:A2, B1:B3)",
        "=FORECAST(1, A1:A3, B1:B4)",
    ] {
        assert!(is_not_available(&context, formula), "{}", formula);
    }
    assert!(is_invalid(&context, "=FORECAST(\"x\", A1:A3, A1:A3)"));
    // A flat line is fine when y, not x, is constant.
    assert_eq!(number(&context, "=SLOPE(B1:B3, A1:A3)"), 0.0);
    assert_eq!(number(&context, "=INTERCEPT(B1:B3, A1:A3)"), 4.0);
}

#[test]
fn fits_skip_pairs_with_a_cell_that_is_not_a_number() {
    // Usable pairs (x s, y m): (1, 2), (2, 4), (3, 6), (5, 10). Row 4 is skipped.
    let context = lengths();
    assert_quantity(quantity(&context, "=SLOPE(C1:C5, B1:B5)"), 2.0, "m/s");
    assert_quantity(quantity(&context, "=INTERCEPT(C1:C5, B1:B5)"), 0.0, "m");
    assert_quantity(quantity(&context, "=CORREL(C1:C5, B1:B5)"), 1.0, "");
    assert_quantity(quantity(&context, "=FORECAST(4s, C1:C5, B1:B5)"), 8.0, "m");
}

#[test]
fn fits_combine_and_convert_units() {
    let context = lengths();
    // x is converted to the unit of the known xs.
    assert_quantity(
        quantity(&context, "=FORECAST(1min, C1:C5, B1:B5)"),
        120.0,
        "m",
    );
    // The inverse fit is seconds per metre.
    let (inverse, unit) = quantity(&context, "=SLOPE(B1:B5, C1:C5)");
    assert_close(inverse, 0.5);
    assert_eq!(unit, quantity(&context, "=1s / 1m").1);
    // x must have the dimension of the known xs.
    assert!(matches!(
        eval(&context, "=FORECAST(4m, C1:C5, B1:B5)"),
        Err(EvalError::IncompatibleUnits { .. })
    ));
    assert!(matches!(
        eval(&context, "=FORECAST(4, C1:C5, B1:B5)"),
        Err(EvalError::IncompatibleUnits { .. })
    ));
}

#[test]
fn a_slope_has_the_unit_the_division_operator_gives() {
    let context = columns(&[
        ("A", &["100 cm", "200 cm", "300 cm"]),
        ("B", &["1 m", "2 m", "3 m"]),
    ]);
    // 100 cm of y for each metre of x: the same as writing 100cm / 1m,
    // which cancels across scales to the plain number 1.
    let slope = quantity(&context, "=SLOPE(A1:A3, B1:B3)");
    assert_close(slope.0, 1.0);
    assert_eq!(slope, quantity(&context, "=100cm / 1m"));
}
