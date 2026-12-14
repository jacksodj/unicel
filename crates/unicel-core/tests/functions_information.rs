//! Information functions: type, blank and error tests, NA, N, UNIT and MAGNITUDE.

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
        "#N/A" | "#DIV/0!" => CellContent::Error(source.to_string()),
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

/// A test's result, which must be a boolean, as 1.0 (TRUE) or 0.0 (FALSE).
fn truth(context: &Cells, formula: &str) -> f64 {
    match value(context, formula).as_bool() {
        Some(true) => 1.0,
        Some(false) => 0.0,
        None => panic!("{} is not a boolean", formula),
    }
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

use unicel_lib::core::cell::{Cell, CellValue};
use unicel_lib::core::table::Sheet;

/// A1 empty, A2 a length, A3 text, A4 #DIV/0!, A5 #N/A, A6 a plain number.
fn sample() -> Cells {
    cells(&[
        ("A1", ""),
        ("A2", "5km"),
        ("A3", "'hello"),
        ("A4", "#DIV/0!"),
        ("A5", "#N/A"),
        ("A6", "42"),
    ])
}

#[test]
fn isnumber_and_istext_classify_values() {
    let c = sample();
    assert_eq!(truth(&c, "=ISNUMBER(1)"), 1.0);
    assert_eq!(truth(&c, "=ISNUMBER(5m)"), 1.0);
    assert_eq!(truth(&c, "=ISNUMBER(A2)"), 1.0);
    assert_eq!(truth(&c, "=ISNUMBER(TRUE)"), 0.0); // a boolean is not a number, as in Excel
    assert_eq!(truth(&c, "=ISNUMBER(\"1\")"), 0.0);
    assert_eq!(truth(&c, "=ISNUMBER(A3)"), 0.0);

    assert_eq!(truth(&c, "=ISTEXT(\"a\")"), 1.0);
    assert_eq!(truth(&c, "=ISTEXT(A3)"), 1.0);
    assert_eq!(truth(&c, "=ISTEXT(\"\")"), 1.0);
    assert_eq!(truth(&c, "=ISTEXT(1)"), 0.0);
    assert_eq!(truth(&c, "=ISTEXT(A2)"), 0.0);
    assert!(value(&c, "=ISNUMBER(5m)").unit.is_dimensionless());
}

#[test]
fn type_tests_do_not_fail_on_blanks_or_errors() {
    let c = sample();
    for formula in [
        "=ISNUMBER(A1)",
        "=ISNUMBER(Z99)",
        "=ISNUMBER(A4)",
        "=ISNUMBER(1/0)",
        "=ISNUMBER(NA())",
        "=ISTEXT(A1)",
        "=ISTEXT(A5)",
        "=ISTEXT(1m + 1s)",
    ] {
        assert_eq!(truth(&c, formula), 0.0, "{}", formula);
    }
}

#[test]
fn isblank_is_true_only_for_a_reference_to_a_blank_cell() {
    let c = sample();
    assert_eq!(truth(&c, "=ISBLANK(A1)"), 1.0);
    assert_eq!(truth(&c, "=ISBLANK(Z99)"), 1.0); // never stored
    assert_eq!(truth(&c, "=ISBLANK(A2)"), 0.0);
    assert_eq!(truth(&c, "=ISBLANK(A3)"), 0.0);
    assert_eq!(truth(&c, "=ISBLANK(A4)"), 0.0);
    assert_eq!(truth(&c, "=ISBLANK(\"\")"), 0.0);
    assert_eq!(truth(&c, "=ISBLANK(0)"), 0.0);
    assert_eq!(truth(&c, "=ISBLANK(1/0)"), 0.0);
    assert!(is_invalid(&c, "=ISBLANK()"));
}

#[test]
fn error_tests_tell_not_available_from_other_errors() {
    let c = sample();
    // (formula, ISERROR, ISERR, ISNA)
    let cases = [
        ("1/0", 1.0, 1.0, 0.0),
        ("NA()", 1.0, 0.0, 1.0),
        // Comparing across dimensions is an error; adding fails soft.
        ("1m > 1s", 1.0, 1.0, 0.0),
        ("1m + 1s", 0.0, 0.0, 0.0),
        ("SQRT(\"x\")", 1.0, 1.0, 0.0),
        ("NO_SUCH_FUNCTION(1)", 1.0, 1.0, 0.0),
        ("1 + NA()", 1.0, 0.0, 1.0),
        ("A4", 1.0, 1.0, 0.0),
        ("A5", 1.0, 0.0, 1.0),
        ("A5 * 2", 1.0, 0.0, 1.0),
        ("A4 + A5", 1.0, 1.0, 0.0),
        ("1", 0.0, 0.0, 0.0),
        ("\"text\"", 0.0, 0.0, 0.0),
        ("A2", 0.0, 0.0, 0.0),
        ("A1", 0.0, 0.0, 0.0), // a blank cell is not an error
        ("Z99", 0.0, 0.0, 0.0),
    ];
    for (argument, is_error, is_err, is_not_available) in cases {
        assert_eq!(
            truth(&c, &format!("=ISERROR({})", argument)),
            is_error,
            "ISERROR({})",
            argument
        );
        assert_eq!(
            truth(&c, &format!("=ISERR({})", argument)),
            is_err,
            "ISERR({})",
            argument
        );
        assert_eq!(
            truth(&c, &format!("=ISNA({})", argument)),
            is_not_available,
            "ISNA({})",
            argument
        );
    }
}

#[test]
fn error_tests_combine_with_if() {
    let c = sample();
    assert_eq!(text(&c, "=IF(ISERROR(A4), \"bad\", \"ok\")"), "bad");
    assert_eq!(text(&c, "=IF(ISNA(A5), \"missing\", \"ok\")"), "missing");
    assert_eq!(number(&c, "=IF(ISBLANK(A1), 0, A1)"), 0.0);
}

#[test]
fn iseven_and_isodd_truncate_towards_zero() {
    let c = sample();
    assert_eq!(truth(&c, "=ISEVEN(4)"), 1.0);
    assert_eq!(truth(&c, "=ISEVEN(5)"), 0.0);
    assert_eq!(truth(&c, "=ISEVEN(0)"), 1.0);
    assert_eq!(truth(&c, "=ISEVEN(2.9)"), 1.0);
    assert_eq!(truth(&c, "=ISEVEN(-1)"), 0.0);
    assert_eq!(truth(&c, "=ISEVEN(-2.5)"), 1.0);
    assert_eq!(truth(&c, "=ISEVEN(A6)"), 1.0);

    assert_eq!(truth(&c, "=ISODD(3)"), 1.0);
    assert_eq!(truth(&c, "=ISODD(4)"), 0.0);
    assert_eq!(truth(&c, "=ISODD(3.9)"), 1.0);
    assert_eq!(truth(&c, "=ISODD(-3)"), 1.0);
    assert_eq!(truth(&c, "=ISODD(0.5)"), 0.0);
    // A blank cell counts as 0, as in Excel.
    assert_eq!(truth(&c, "=ISEVEN(A1)"), 1.0);
    assert_eq!(truth(&c, "=ISODD(A1)"), 0.0);
}

#[test]
fn iseven_and_isodd_reject_text_units_and_errors() {
    let c = sample();
    assert!(is_invalid(&c, "=ISEVEN(\"x\")"));
    assert!(is_invalid(&c, "=ISODD(A3)"));
    // Whether a length is even depends on the unit it is written in.
    assert!(is_invalid(&c, "=ISEVEN(4m)"));
    assert!(is_invalid(&c, "=ISODD(A2)"));
    assert!(is_div0(&c, "=ISEVEN(1/0)"));
    assert!(is_na(&c, "=ISODD(NA())"));
}

#[test]
fn na_is_the_not_available_error() {
    let c = sample();
    let error = eval(&c, "=NA()").unwrap_err();
    assert!(error.is_not_available());
    assert_eq!(error.excel_code(), "#N/A");
    assert!(is_na(&c, "=NA() + 1"));
    assert!(is_na(&c, "=SUM(1, NA())"));
    assert!(is_invalid(&c, "=NA(1)"));
}

#[test]
fn n_keeps_numbers_and_turns_text_into_zero() {
    let c = sample();
    assert_eq!(number(&c, "=N(7)"), 7.0);
    assert_eq!(quantity(&c, "=N(5m)"), (5.0, "m".to_string()));
    assert_eq!(quantity(&c, "=N(A2)"), (5.0, "km".to_string()));
    assert_eq!(number(&c, "=N(TRUE)"), 1.0);
    assert_eq!(number(&c, "=N(\"7\")"), 0.0);
    assert_eq!(number(&c, "=N(A3)"), 0.0);
    assert_eq!(number(&c, "=N(A1)"), 0.0);
    assert!(value(&c, "=N(A3)").unit.is_dimensionless());
    assert!(is_div0(&c, "=N(1/0)"));
    assert!(is_na(&c, "=N(NA())"));
    // A reference to a failed cell fails the same way.
    assert!(is_div0(&c, "=N(A4)"));
    assert!(is_na(&c, "=N(A5)"));
}

#[test]
fn unit_returns_the_unit_as_text() {
    let c = sample();
    assert_eq!(text(&c, "=UNIT(5km)"), "km");
    assert_eq!(text(&c, "=UNIT(A2)"), "km");
    assert_eq!(text(&c, "=UNIT(5)"), "");
    assert_eq!(text(&c, "=UNIT(A6)"), "");
    assert_eq!(text(&c, "=UNIT(A1)"), "");
    assert_eq!(text(&c, "=UNIT(10m/s)"), "m/s");
    // Units that cancel leave nothing behind.
    assert_eq!(text(&c, "=UNIT(10m / 2m)"), "");
    assert_eq!(text(&c, "=\"in \" & UNIT(A2)"), "in km");
    assert!(is_invalid(&c, "=UNIT(\"x\")"));
    assert!(is_div0(&c, "=UNIT(1/0)"));
}

#[test]
fn magnitude_strips_the_unit_without_converting() {
    let c = sample();
    assert_eq!(quantity(&c, "=MAGNITUDE(5km)"), (5.0, String::new()));
    assert_eq!(quantity(&c, "=MAGNITUDE(A2)"), (5.0, String::new()));
    assert_eq!(number(&c, "=MAGNITUDE(42)"), 42.0);
    assert_eq!(number(&c, "=MAGNITUDE(A1)"), 0.0);
    // The bare number can be used where a unit would be rejected or wrong.
    assert_eq!(number(&c, "=MAGNITUDE(5km) + 2"), 7.0);
    assert_eq!(truth(&c, "=ISEVEN(MAGNITUDE(4m))"), 1.0);
    assert_eq!(number(&c, "=MAGNITUDE(CONVERT(5km, 1m))"), 5000.0);
    assert!(is_invalid(&c, "=MAGNITUDE(\"x\")"));
    assert!(is_na(&c, "=MAGNITUDE(NA())"));
}

#[test]
fn error_tests_see_through_cells_of_a_real_sheet() {
    let mut sheet = Sheet::new();
    let set = |sheet: &mut Sheet, addr: &str, formula: &str| {
        sheet
            .set(CellAddr::parse(addr).unwrap(), Cell::with_formula(formula))
            .unwrap();
    };
    set(&mut sheet, "A1", "=NA()");
    set(&mut sheet, "A2", "=A1 + 1");
    set(&mut sheet, "A3", "=1/0");
    sheet
        .recalculate(&[
            CellAddr::parse("A1").unwrap(),
            CellAddr::parse("A3").unwrap(),
        ])
        .unwrap();

    let check = |formula: &str| match sheet.evaluate_formula(formula).unwrap().0 {
        CellValue::Number(n) => n,
        // A test's TRUE or FALSE, as 1 or 0.
        CellValue::Boolean(b) if formula.starts_with("=IS") => f64::from(u8::from(b)),
        other => panic!("{} gave {:?}", formula, other),
    };
    assert_eq!(check("=ISNA(A1)"), 1.0);
    assert_eq!(check("=ISNA(A2)"), 1.0); // #N/A carried through a second cell
    assert_eq!(check("=ISERR(A1)"), 0.0);
    assert_eq!(check("=ISERROR(A2)"), 1.0);
    assert_eq!(check("=ISNA(A3)"), 0.0);
    assert_eq!(check("=ISERR(A3)"), 1.0);
    assert_eq!(check("=IFNA(A2, 7)"), 7.0);
    assert_eq!(check("=IFERROR(A3, 8)"), 8.0);
    assert_eq!(check("=ISBLANK(B1)"), 1.0);
    assert!(sheet.evaluate_formula("=IFNA(A3, 7)").is_err());
}
