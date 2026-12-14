//! Lookup functions: VLOOKUP, HLOOKUP, XLOOKUP, MATCH, INDEX, CHOOSE, ROWS,
//! COLUMNS, ROW and COLUMN.

use std::collections::HashMap;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::UnitLibrary;

/// Cells held in a plain map.
struct Cells(HashMap<CellAddr, CellContent>);

impl EvalContext for Cells {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }
}

/// Build cells from `(address, content)` pairs. Content is a formula literal
/// (`1000m`, `42`), text after a leading `'`, an empty string for an empty
/// cell, or `#N/A` / `#DIV/0!` for a cell whose formula failed that way.
fn cells(entries: &[(&str, &str)]) -> Cells {
    let library = UnitLibrary::new();
    let content = |source: &str| match source {
        "" => CellContent::Empty,
        "#N/A" => CellContent::Error(EvalError::NotAvailable("NA()".to_string()).to_string()),
        "#DIV/0!" => CellContent::Error(EvalError::DivisionByZero.to_string()),
        text if text.starts_with('\'') => CellContent::Text(text[1..].to_string()),
        literal => Evaluator::new(&library)
            .eval(&parse_formula(literal).expect("cell literal parses"))
            .expect("cell literal evaluates")
            .into(),
    };
    Cells(
        entries
            .iter()
            .map(|(addr, source)| (CellAddr::parse(addr).expect("address"), content(source)))
            .collect(),
    )
}

fn eval(context: &Cells, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr =
        parse_formula(formula).unwrap_or_else(|e| panic!("{} did not parse: {}", formula, e));
    Evaluator::with_context(&library, context).eval(&expr)
}

fn value(context: &Cells, formula: &str) -> EvalResult {
    eval(context, formula).unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
}

fn number(context: &Cells, formula: &str) -> f64 {
    value(context, formula)
        .as_number()
        .unwrap_or_else(|| panic!("{} is not a number", formula))
}

fn text(context: &Cells, formula: &str) -> String {
    value(context, formula)
        .as_text()
        .unwrap_or_else(|| panic!("{} is not text", formula))
        .to_string()
}

/// The number and the unit of a result, e.g. `(5.0, "m")`.
fn quantity(context: &Cells, formula: &str) -> (f64, String) {
    let result = value(context, formula);
    (
        result
            .as_number()
            .unwrap_or_else(|| panic!("{} is not a number", formula)),
        result.unit.to_string(),
    )
}

fn is_na(context: &Cells, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::NotAvailable(_)))
}

fn is_invalid(context: &Cells, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::InvalidOperation(_)))
}

fn is_div0(context: &Cells, formula: &str) -> bool {
    matches!(eval(context, formula), Err(EvalError::DivisionByZero))
}

/// The sheet every test reads:
///
/// ```text
///      A        B       C      |  E        F  |  H   |  N  O
/// 1    100 m    short   5 kg   |  apple    1  |  40  |  x  1
/// 2    1000 m   medium  8 kg   |  Banana   2  |  30  |  y  2
/// 3    5000 m   long    12 kg  |  cherry   3  |  20  |  x  3
/// 4    10000 m  (blank) 20 kg  |  what?    4  |  10  |
///
/// 6    1        2       3      4        (A6:D7: a horizontal table)
/// 7    10 kg    20 kg   30 kg  40 kg
///
/// 9    1  2  2  3                       (J9:M9: ascending, with a repeat)
/// 11   #N/A  7   and  A12 = 1, B12 = #DIV/0!   (cells whose formulas failed)
/// ```
fn sample() -> Cells {
    cells(&[
        ("A1", "100m"),
        ("B1", "'short"),
        ("C1", "5kg"),
        ("A2", "1000m"),
        ("B2", "'medium"),
        ("C2", "8kg"),
        ("A3", "5000m"),
        ("B3", "'long"),
        ("C3", "12kg"),
        ("A4", "10000m"),
        ("B4", ""),
        ("C4", "20kg"),
        ("E1", "'apple"),
        ("F1", "1"),
        ("E2", "'Banana"),
        ("F2", "2"),
        ("E3", "'cherry"),
        ("F3", "3"),
        ("E4", "'what?"),
        ("F4", "4"),
        ("H1", "40"),
        ("H2", "30"),
        ("H3", "20"),
        ("H4", "10"),
        ("N1", "'x"),
        ("O1", "1"),
        ("N2", "'y"),
        ("O2", "2"),
        ("N3", "'x"),
        ("O3", "3"),
        ("A6", "1"),
        ("B6", "2"),
        ("C6", "3"),
        ("D6", "4"),
        ("A7", "10kg"),
        ("B7", "20kg"),
        ("C7", "30kg"),
        ("D7", "40kg"),
        ("J9", "1"),
        ("K9", "2"),
        ("L9", "2"),
        ("M9", "3"),
        ("A11", "#N/A"),
        ("B11", "7"),
        ("A12", "1"),
        ("B12", "#DIV/0!"),
    ])
}

fn kg(n: f64) -> (f64, String) {
    (n, "kg".to_string())
}

// --- VLOOKUP -------------------------------------------------------------

#[test]
fn vlookup_exact_finds_the_row_and_returns_the_cell_with_its_unit() {
    let c = sample();
    assert_eq!(text(&c, "=VLOOKUP(1000m, A1:C4, 2, FALSE)"), "medium");
    assert_eq!(quantity(&c, "=VLOOKUP(5000m, A1:C4, 3, FALSE)"), kg(12.0));
    assert_eq!(
        quantity(&c, "=VLOOKUP(100m, A1:C4, 1, 0)"),
        (100.0, "m".to_string())
    );
    assert_eq!(number(&c, "=VLOOKUP(2, F1:F4, 1, FALSE)"), 2.0);
}

#[test]
fn vlookup_is_unit_aware() {
    let c = sample();
    // 1 km finds the cell holding 1000 m.
    assert_eq!(text(&c, "=VLOOKUP(1km, A1:C4, 2, FALSE)"), "medium");
    assert_eq!(quantity(&c, "=VLOOKUP(10km, A1:C4, 3, FALSE)"), kg(20.0));
    assert_eq!(text(&c, "=VLOOKUP(3km, A1:C4, 2)"), "medium");
    assert_eq!(text(&c, "=VLOOKUP(10000cm, A1:C4, 2, FALSE)"), "short");
    // Another dimension, or no unit at all, finds nothing; it is not a unit error.
    assert!(is_na(&c, "=VLOOKUP(1000s, A1:C4, 2, FALSE)"));
    assert!(is_na(&c, "=VLOOKUP(1000, A1:C4, 2, FALSE)"));
    assert!(is_na(&c, "=VLOOKUP(1000s, A1:C4, 2)"));
    assert!(is_na(&c, "=VLOOKUP(\"1000\", A1:C4, 2, FALSE)"));
}

#[test]
fn vlookup_approximate_takes_the_largest_value_not_above_the_lookup() {
    let c = sample();
    assert_eq!(text(&c, "=VLOOKUP(4999m, A1:C4, 2)"), "medium");
    assert_eq!(text(&c, "=VLOOKUP(5000m, A1:C4, 2, TRUE)"), "long");
    assert_eq!(text(&c, "=VLOOKUP(100m, A1:C4, 2, 1)"), "short");
    assert_eq!(quantity(&c, "=VLOOKUP(99km, A1:C4, 3)"), kg(20.0));
    // Below the first value there is nothing to return.
    assert!(is_na(&c, "=VLOOKUP(99m, A1:C4, 2)"));
    // Text is ordered ignoring case: banana < blueberry < cherry.
    assert_eq!(number(&c, "=VLOOKUP(\"blueberry\", E1:F3, 2)"), 2.0);
    // Exact mode does not fall back to a neighbour.
    assert!(is_na(&c, "=VLOOKUP(4999m, A1:C4, 2, FALSE)"));
}

#[test]
fn vlookup_matches_text_ignoring_case_and_with_wildcards() {
    let c = sample();
    assert_eq!(number(&c, "=VLOOKUP(\"BANANA\", E1:F4, 2, FALSE)"), 2.0);
    assert_eq!(number(&c, "=VLOOKUP(\"b*\", E1:F4, 2, FALSE)"), 2.0);
    assert_eq!(number(&c, "=VLOOKUP(\"?herry\", E1:F4, 2, FALSE)"), 3.0);
    assert_eq!(number(&c, "=VLOOKUP(\"*an*\", E1:F4, 2, FALSE)"), 2.0);
    assert_eq!(number(&c, "=VLOOKUP(\"*\", E1:F4, 2, FALSE)"), 1.0);
    assert_eq!(number(&c, "=VLOOKUP(\"*e\", E1:F4, 2, FALSE)"), 1.0);
    // ~ makes a wildcard literal.
    assert_eq!(number(&c, "=VLOOKUP(\"what~?\", E1:F4, 2, FALSE)"), 4.0);
    assert_eq!(number(&c, "=VLOOKUP(\"wha??\", E1:F4, 2, FALSE)"), 4.0);
    assert!(is_na(&c, "=VLOOKUP(\"?\", E1:F4, 2, FALSE)"));
    assert!(is_na(&c, "=VLOOKUP(\"ch~*\", E1:F4, 2, FALSE)"));
    assert!(is_na(&c, "=VLOOKUP(\"cher\", E1:F4, 2, FALSE)"));
    // A wildcard never matches a number.
    assert!(is_na(&c, "=VLOOKUP(\"*\", A1:C4, 2, FALSE)"));
}

#[test]
fn vlookup_returns_zero_for_a_blank_result_cell() {
    let c = sample();
    assert_eq!(number(&c, "=VLOOKUP(10km, A1:C4, 2, FALSE)"), 0.0);
}

#[test]
fn vlookup_rejects_a_column_outside_the_table() {
    let c = sample();
    assert!(is_invalid(&c, "=VLOOKUP(1km, A1:C4, 4, FALSE)"));
    assert!(is_invalid(&c, "=VLOOKUP(1km, A1:C4, 0, FALSE)"));
    assert!(is_invalid(&c, "=VLOOKUP(1km, A1:C4, -1, FALSE)"));
    assert!(is_invalid(&c, "=VLOOKUP(1km, A1:C4, 2m, FALSE)"));
    assert!(is_invalid(&c, "=VLOOKUP(1km, A1:C4, \"2\", FALSE)"));
    assert!(is_invalid(&c, "=VLOOKUP(1km, A1:C4)"));
}

#[test]
fn lookups_skip_failed_key_cells_and_report_a_failed_result_cell() {
    let c = sample();
    // A11 failed, so only A12 can match.
    assert_eq!(number(&c, "=MATCH(1, A11:A12, 0)"), 2.0);
    assert_eq!(number(&c, "=VLOOKUP(1, A11:B12, 1, FALSE)"), 1.0);
    // The cell found holds an error: the lookup fails, but not with #N/A.
    assert!(is_invalid(&c, "=VLOOKUP(1, A11:B12, 2, FALSE)"));
    assert_eq!(
        number(&c, "=IFERROR(VLOOKUP(1, A11:B12, 2, FALSE), -1)"),
        -1.0
    );
    // An error or a blank as the lookup value.
    assert!(is_div0(&c, "=VLOOKUP(1/0, A1:C4, 2, FALSE)"));
    assert!(is_na(&c, "=VLOOKUP(Z99, A1:C4, 2, FALSE)"));
}

#[test]
fn not_found_can_be_caught_with_ifna() {
    let c = sample();
    assert_eq!(
        text(&c, "=IFNA(VLOOKUP(7km, A1:C4, 2, FALSE), \"none\")"),
        "none"
    );
    assert_eq!(
        value(&c, "=ISNA(MATCH(\"kiwi\", E1:E4, 0))").as_bool(),
        Some(true)
    );
}

// --- HLOOKUP -------------------------------------------------------------

#[test]
fn hlookup_searches_the_first_row() {
    let c = sample();
    assert_eq!(quantity(&c, "=HLOOKUP(3, A6:D7, 2, FALSE)"), kg(30.0));
    assert_eq!(number(&c, "=HLOOKUP(3, A6:D7, 1, FALSE)"), 3.0);
    assert_eq!(quantity(&c, "=HLOOKUP(2.5, A6:D7, 2)"), kg(20.0));
    assert_eq!(quantity(&c, "=HLOOKUP(99, A6:D7, 2, TRUE)"), kg(40.0));
    assert!(is_na(&c, "=HLOOKUP(2.5, A6:D7, 2, FALSE)"));
    assert!(is_na(&c, "=HLOOKUP(0, A6:D7, 2)"));
    assert!(is_invalid(&c, "=HLOOKUP(3, A6:D7, 3, FALSE)"));
    assert!(is_invalid(&c, "=HLOOKUP(3, A6:D7, 0, FALSE)"));
}

#[test]
fn hlookup_is_unit_aware_and_supports_wildcards() {
    let c = cells(&[
        ("A1", "1000g"),
        ("B1", "2000g"),
        ("A2", "'light"),
        ("B2", "'heavy"),
        ("A3", "'north"),
        ("B3", "'south"),
        ("A4", "10"),
        ("B4", "20"),
    ]);
    assert_eq!(text(&c, "=HLOOKUP(2kg, A1:B2, 2, FALSE)"), "heavy");
    assert_eq!(text(&c, "=HLOOKUP(1.5kg, A1:B2, 2)"), "light");
    assert!(is_na(&c, "=HLOOKUP(2m, A1:B2, 2, FALSE)"));
    assert_eq!(number(&c, "=HLOOKUP(\"s*\", A3:B4, 2, FALSE)"), 20.0);
}

// --- MATCH ---------------------------------------------------------------

#[test]
fn match_exact_returns_the_one_based_position() {
    let c = sample();
    assert_eq!(number(&c, "=MATCH(5000m, A1:A4, 0)"), 3.0);
    assert_eq!(number(&c, "=MATCH(1km, A1:A4, 0)"), 2.0);
    assert_eq!(number(&c, "=MATCH(3, A6:D6, 0)"), 3.0);
    assert_eq!(number(&c, "=MATCH(\"CHERRY\", E1:E4, 0)"), 3.0);
    assert_eq!(number(&c, "=MATCH(\"ch*\", E1:E4, 0)"), 3.0);
    // The first of several equal cells.
    assert_eq!(number(&c, "=MATCH(2, J9:M9, 0)"), 2.0);
    assert!(value(&c, "=MATCH(1km, A1:A4, 0)").unit.is_dimensionless());
    assert!(is_na(&c, "=MATCH(7km, A1:A4, 0)"));
    assert!(is_na(&c, "=MATCH(5000kg, A1:A4, 0)"));
}

#[test]
fn match_approximate_follows_the_match_type() {
    let c = sample();
    // 1 (the default): largest value not above the lookup, ascending data.
    assert_eq!(number(&c, "=MATCH(3km, A1:A4)"), 2.0);
    assert_eq!(number(&c, "=MATCH(3km, A1:A4, 1)"), 2.0);
    assert_eq!(number(&c, "=MATCH(2.5, A6:D6, 1)"), 2.0);
    assert_eq!(number(&c, "=MATCH(99, A6:D6)"), 4.0);
    // Excel returns the last of several equal cells.
    assert_eq!(number(&c, "=MATCH(2, J9:M9, 1)"), 3.0);
    assert!(is_na(&c, "=MATCH(50m, A1:A4, 1)"));
    // -1: smallest value not below the lookup, descending data.
    assert_eq!(number(&c, "=MATCH(25, H1:H4, -1)"), 2.0);
    assert_eq!(number(&c, "=MATCH(30, H1:H4, -1)"), 2.0);
    assert_eq!(number(&c, "=MATCH(5, H1:H4, -1)"), 4.0);
    assert!(is_na(&c, "=MATCH(50, H1:H4, -1)"));
}

#[test]
fn match_needs_a_single_row_or_column() {
    let c = sample();
    assert!(is_invalid(&c, "=MATCH(1km, A1:C4, 0)"));
    assert!(is_invalid(&c, "=MATCH(1km, A1:A4, 1m)"));
    assert!(is_invalid(&c, "=MATCH(1km)"));
    // A single value is a one-cell range.
    assert_eq!(number(&c, "=MATCH(5, 5, 0)"), 1.0);
}

// --- INDEX ---------------------------------------------------------------

#[test]
fn index_returns_the_cell_at_a_row_and_column() {
    let c = sample();
    assert_eq!(text(&c, "=INDEX(A1:C4, 2, 2)"), "medium");
    assert_eq!(
        quantity(&c, "=INDEX(A1:C4, 3, 1)"),
        (5000.0, "m".to_string())
    );
    assert_eq!(quantity(&c, "=INDEX(A1:C4, 4, 3)"), kg(20.0));
    // A blank cell is 0.
    assert_eq!(number(&c, "=INDEX(A1:C4, 4, 2)"), 0.0);
    // Fractions are truncated, as in Excel.
    assert_eq!(text(&c, "=INDEX(A1:C4, 2.9, 2.1)"), "medium");
}

#[test]
fn index_with_one_index_runs_along_a_row_or_column() {
    let c = sample();
    assert_eq!(quantity(&c, "=INDEX(A1:A4, 3)"), (5000.0, "m".to_string()));
    assert_eq!(number(&c, "=INDEX(A6:D6, 2)"), 2.0);
    assert_eq!(quantity(&c, "=INDEX(A7:D7, 4)"), kg(40.0));
    assert_eq!(number(&c, "=INDEX(A6:D6, 1, 3)"), 3.0);
    assert_eq!(number(&c, "=INDEX(F2, 1)"), 2.0);
    // A rectangle needs both indexes.
    assert!(is_invalid(&c, "=INDEX(A1:C4, 2)"));
}

#[test]
fn index_rejects_positions_outside_the_range() {
    let c = sample();
    assert!(is_invalid(&c, "=INDEX(A1:C4, 5, 1)"));
    assert!(is_invalid(&c, "=INDEX(A1:C4, 1, 4)"));
    assert!(is_invalid(&c, "=INDEX(A1:C4, 0, 1)"));
    assert!(is_invalid(&c, "=INDEX(A1:C4, 1, -1)"));
    assert!(is_invalid(&c, "=INDEX(A1:A4, 5)"));
    assert!(is_invalid(&c, "=INDEX(A6:D6, 5)"));
    assert!(is_invalid(&c, "=INDEX(A1:A4, 1m)"));
    assert!(is_invalid(&c, "=INDEX(A1:A4, \"1\")"));
    assert!(is_invalid(&c, "=INDEX(A1:A4)"));
}

#[test]
fn index_and_match_work_together() {
    let c = sample();
    assert_eq!(
        quantity(&c, "=INDEX(C1:C4, MATCH(5km, A1:A4, 0))"),
        kg(12.0)
    );
    assert_eq!(
        quantity(&c, "=INDEX(A1:A4, MATCH(\"long\", B1:B4, 0))"),
        (5000.0, "m".to_string())
    );
    // The result keeps its unit in later arithmetic.
    assert_eq!(quantity(&c, "=INDEX(C1:C4, 1) + 500g"), kg(5.5));
}

// --- XLOOKUP -------------------------------------------------------------

#[test]
fn xlookup_exact_is_the_default() {
    let c = sample();
    assert_eq!(quantity(&c, "=XLOOKUP(1km, A1:A4, C1:C4)"), kg(8.0));
    assert_eq!(text(&c, "=XLOOKUP(5000m, A1:A4, B1:B4)"), "long");
    assert_eq!(number(&c, "=XLOOKUP(\"banana\", E1:E4, F1:F4)"), 2.0);
    // Looking to the left is fine.
    assert_eq!(
        quantity(&c, "=XLOOKUP(\"long\", B1:B4, A1:A4)"),
        (5000.0, "m".to_string())
    );
    assert_eq!(quantity(&c, "=XLOOKUP(3, A6:D6, A7:D7)"), kg(30.0));
    // A blank result cell is 0.
    assert_eq!(number(&c, "=XLOOKUP(10km, A1:A4, B1:B4)"), 0.0);
    assert!(is_na(&c, "=XLOOKUP(3km, A1:A4, C1:C4)"));
    assert!(is_na(&c, "=XLOOKUP(1000s, A1:A4, C1:C4)"));
    // Without match_mode 2 a wildcard is an ordinary character.
    assert!(is_na(&c, "=XLOOKUP(\"b*\", E1:E4, F1:F4)"));
}

#[test]
fn xlookup_if_not_found_is_lazy() {
    let c = sample();
    assert_eq!(text(&c, "=XLOOKUP(3km, A1:A4, C1:C4, \"none\")"), "none");
    assert_eq!(quantity(&c, "=XLOOKUP(3km, A1:A4, C1:C4, 0kg)"), kg(0.0));
    assert_eq!(quantity(&c, "=XLOOKUP(1km, A1:A4, C1:C4, 1/0)"), kg(8.0));
    assert!(is_div0(&c, "=XLOOKUP(3km, A1:A4, C1:C4, 1/0)"));
}

#[test]
fn xlookup_match_modes() {
    let c = sample();
    // -1: exact or next smaller; 1: exact or next larger.
    assert_eq!(
        text(&c, "=XLOOKUP(3km, A1:A4, B1:B4, \"none\", -1)"),
        "medium"
    );
    assert_eq!(text(&c, "=XLOOKUP(3km, A1:A4, B1:B4, \"none\", 1)"), "long");
    assert_eq!(
        text(&c, "=XLOOKUP(1km, A1:A4, B1:B4, \"none\", -1)"),
        "medium"
    );
    assert_eq!(
        text(&c, "=XLOOKUP(1km, A1:A4, B1:B4, \"none\", 1)"),
        "medium"
    );
    assert_eq!(
        text(&c, "=XLOOKUP(50m, A1:A4, B1:B4, \"none\", -1)"),
        "none"
    );
    assert_eq!(
        text(&c, "=XLOOKUP(50m, A1:A4, B1:B4, \"none\", 1)"),
        "short"
    );
    assert_eq!(
        text(&c, "=XLOOKUP(50km, A1:A4, C1:C4, \"none\", 1)"),
        "none"
    );
    // The data need not be sorted: H is descending.
    assert_eq!(number(&c, "=XLOOKUP(25, H1:H4, H1:H4, 0, -1)"), 20.0);
    assert_eq!(number(&c, "=XLOOKUP(25, H1:H4, H1:H4, 0, 1)"), 30.0);
    // 2: wildcards.
    assert_eq!(number(&c, "=XLOOKUP(\"b*\", E1:E4, F1:F4, 0, 2)"), 2.0);
    assert_eq!(number(&c, "=XLOOKUP(\"?pple\", E1:E4, F1:F4, 0, 2)"), 1.0);
    assert_eq!(number(&c, "=XLOOKUP(\"z*\", E1:E4, F1:F4, -1, 2)"), -1.0);
    assert!(is_invalid(&c, "=XLOOKUP(1km, A1:A4, B1:B4, 0, 5)"));
    assert!(is_invalid(&c, "=XLOOKUP(1km, A1:A4, B1:B4, 0, 1m)"));
}

#[test]
fn xlookup_search_modes() {
    let c = sample();
    assert_eq!(number(&c, "=XLOOKUP(\"x\", N1:N3, O1:O3)"), 1.0);
    assert_eq!(number(&c, "=XLOOKUP(\"x\", N1:N3, O1:O3, 0, 0, 1)"), 1.0);
    assert_eq!(number(&c, "=XLOOKUP(\"x\", N1:N3, O1:O3, 0, 0, -1)"), 3.0);
    assert_eq!(number(&c, "=XLOOKUP(\"?\", N1:N3, O1:O3, 0, 2, -1)"), 3.0);
    // The binary modes search in the same direction.
    assert_eq!(number(&c, "=XLOOKUP(3, A6:D6, A6:D6, 0, 0, 2)"), 3.0);
    assert_eq!(number(&c, "=XLOOKUP(\"x\", N1:N3, O1:O3, 0, 0, -2)"), 3.0);
    assert!(is_invalid(&c, "=XLOOKUP(\"x\", N1:N3, O1:O3, 0, 0, 0)"));
    assert!(is_invalid(&c, "=XLOOKUP(\"x\", N1:N3, O1:O3, 0, 0, 3)"));
}

#[test]
fn xlookup_needs_two_vectors_of_the_same_length() {
    let c = sample();
    assert!(is_invalid(&c, "=XLOOKUP(1km, A1:A4, C1:C3)"));
    assert!(is_invalid(&c, "=XLOOKUP(1km, A1:B4, C1:C4)"));
    assert!(is_invalid(&c, "=XLOOKUP(1km, A1:A4, B1:C4)"));
    assert!(is_invalid(&c, "=XLOOKUP(1km, A1:A4)"));
}

// --- CHOOSE --------------------------------------------------------------

#[test]
fn choose_returns_the_value_at_the_index() {
    let c = sample();
    assert_eq!(text(&c, "=CHOOSE(2, \"a\", \"b\", \"c\")"), "b");
    assert_eq!(number(&c, "=CHOOSE(1, 10, 20)"), 10.0);
    assert_eq!(quantity(&c, "=CHOOSE(3, 1m, 2s, 3kg)"), kg(3.0));
    assert_eq!(
        quantity(&c, "=CHOOSE(F2, A1, A2)"),
        (1000.0, "m".to_string())
    );
    // Fractions are truncated, as in Excel.
    assert_eq!(text(&c, "=CHOOSE(1.9, \"a\", \"b\")"), "a");
}

#[test]
fn choose_evaluates_only_the_chosen_value() {
    let c = sample();
    assert_eq!(
        quantity(&c, "=CHOOSE(2, 1/0, 5m, 1/0)"),
        (5.0, "m".to_string())
    );
    assert!(is_div0(&c, "=CHOOSE(1, 1/0, 5m)"));
}

#[test]
fn choose_rejects_an_index_outside_the_list() {
    let c = sample();
    assert!(is_invalid(&c, "=CHOOSE(0, 1, 2)"));
    assert!(is_invalid(&c, "=CHOOSE(3, 1, 2)"));
    assert!(is_invalid(&c, "=CHOOSE(-1, 1, 2)"));
    assert!(is_invalid(&c, "=CHOOSE(1m, 1, 2)"));
    assert!(is_invalid(&c, "=CHOOSE(\"1\", 1, 2)"));
    assert!(is_invalid(&c, "=CHOOSE(1)"));
}

// --- ROWS, COLUMNS, ROW, COLUMN -----------------------------------------

#[test]
fn rows_and_columns_measure_a_range() {
    let c = sample();
    assert_eq!(number(&c, "=ROWS(A1:C4)"), 4.0);
    assert_eq!(number(&c, "=COLUMNS(A1:C4)"), 3.0);
    assert_eq!(number(&c, "=ROWS(A6:D6)"), 1.0);
    assert_eq!(number(&c, "=COLUMNS(A6:D6)"), 4.0);
    assert_eq!(number(&c, "=COLUMNS(C4:A1)"), 3.0);
    assert_eq!(number(&c, "=ROWS(B2)"), 1.0);
    assert_eq!(number(&c, "=COLUMNS(5m)"), 1.0);
    // The cells are not read, so blanks and failed cells do not matter.
    assert_eq!(number(&c, "=ROWS(A11:B12)"), 2.0);
    assert_eq!(number(&c, "=ROWS(X1:Z50)"), 50.0);
    assert!(value(&c, "=ROWS(A1:C4)").unit.is_dimensionless());
    assert_eq!(number(&c, "=ROWS(A1:C4) * COLUMNS(A1:C4)"), 12.0);
    assert!(is_div0(&c, "=ROWS(1/0)"));
    assert!(is_invalid(&c, "=ROWS()"));
}

#[test]
fn row_and_column_give_the_position_of_a_reference() {
    let c = sample();
    assert_eq!(number(&c, "=ROW(B7)"), 7.0);
    assert_eq!(number(&c, "=COLUMN(B7)"), 2.0);
    assert_eq!(number(&c, "=COLUMN(AA1)"), 27.0);
    // A range reports its top-left cell, whichever way round it is written.
    assert_eq!(number(&c, "=ROW(C3:E9)"), 3.0);
    assert_eq!(number(&c, "=COLUMN(C3:E9)"), 3.0);
    assert_eq!(number(&c, "=ROW(E9:C3)"), 3.0);
    assert_eq!(number(&c, "=COLUMN(E9:C3)"), 3.0);
    // The cell itself is not read.
    assert_eq!(number(&c, "=ROW(Z99)"), 99.0);
    assert_eq!(number(&c, "=ROW(A11)"), 11.0);
    assert!(value(&c, "=COLUMN(B7)").unit.is_dimensionless());
}

#[test]
fn row_and_column_require_a_reference() {
    let c = sample();
    for formula in ["=ROW()", "=COLUMN()"] {
        match eval(&c, formula) {
            Err(EvalError::InvalidOperation(message)) => {
                assert!(message.contains("requires a cell reference"), "{}", message)
            }
            other => panic!("{} gave {:?}", formula, other),
        }
    }
    assert!(is_invalid(&c, "=ROW(5)"));
    assert!(is_invalid(&c, "=COLUMN(\"A1\")"));
    assert!(is_invalid(&c, "=ROW(A1 + 1)"));
    assert!(is_invalid(&c, "=ROW(A1, B1)"));
}
