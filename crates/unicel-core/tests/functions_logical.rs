//! Logical functions: IF, IFS, SWITCH, XOR, IFERROR, IFNA, TRUE and FALSE.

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

/// A result that must be a boolean, as 1.0 (TRUE) or 0.0 (FALSE).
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

fn none() -> Cells {
    cells(&[])
}

#[test]
fn if_takes_two_or_three_arguments() {
    let c = none();
    assert_eq!(number(&c, "=IF(1, 10, 20)"), 10.0);
    assert_eq!(number(&c, "=IF(0, 10, 20)"), 20.0);
    assert_eq!(number(&c, "=IF(3>2, 10)"), 10.0);
    // Excel returns FALSE here, and so does Unicel.
    assert_eq!(truth(&c, "=IF(3<2, 10)"), 0.0);
    assert!(value(&c, "=IF(3<2, 10m)").unit.is_dimensionless());
    assert!(is_invalid(&c, "=IF(1)"));
    assert!(is_invalid(&c, "=IF(1, 2, 3, 4)"));
    assert!(is_invalid(&c, "=IF(\"yes\", 1, 2)"));
}

#[test]
fn if_returns_the_unit_of_the_chosen_branch() {
    let c = none();
    assert_eq!(
        quantity(&c, "=IF(1km>500m, 5m, 3s)"),
        (5.0, "m".to_string())
    );
    assert_eq!(
        quantity(&c, "=IF(1km<500m, 5m, 3s)"),
        (3.0, "s".to_string())
    );
    assert_eq!(text(&c, "=IF(TRUE, \"yes\", \"no\")"), "yes");
}

#[test]
fn if_evaluates_only_the_chosen_branch() {
    let c = none();
    assert_eq!(number(&c, "=IF(1, 2, 1/0)"), 2.0);
    assert_eq!(number(&c, "=IF(0, 1/0, 3)"), 3.0);
    assert_eq!(truth(&c, "=IF(0, 1/0)"), 0.0);
    assert!(is_div0(&c, "=IF(1, 1/0, 3)"));
    assert!(is_div0(&c, "=IF(1/0, 1, 2)"));
}

#[test]
fn ifs_returns_the_first_true_pair() {
    let c = none();
    assert_eq!(number(&c, "=IFS(1, 10, 1, 20)"), 10.0);
    assert_eq!(number(&c, "=IFS(0, 10, 1, 20)"), 20.0);
    assert_eq!(
        text(&c, "=IFS(5>10, \"big\", 5>1, \"medium\", TRUE, \"small\")"),
        "medium"
    );
    assert_eq!(quantity(&c, "=IFS(2m>100cm, 7kg)"), (7.0, "kg".to_string()));
}

#[test]
fn ifs_is_lazy() {
    let c = none();
    // Neither the skipped value nor anything after the match is evaluated.
    assert_eq!(number(&c, "=IFS(0, 1/0, 1, 7)"), 7.0);
    assert_eq!(number(&c, "=IFS(1, 7, 1/0, 2)"), 7.0);
    assert!(is_div0(&c, "=IFS(1/0, 1, 1, 2)"));
}

#[test]
fn ifs_without_a_true_condition_is_not_available() {
    let c = none();
    assert!(is_na(&c, "=IFS(0, 1)"));
    assert!(is_na(&c, "=IFS(0, 1, 1>2, 2)"));
    assert_eq!(number(&c, "=IFNA(IFS(0, 1), 99)"), 99.0);
}

#[test]
fn ifs_rejects_an_odd_argument_count_and_text_conditions() {
    let c = none();
    assert!(is_invalid(&c, "=IFS(1, 2, 3)"));
    assert!(is_invalid(&c, "=IFS(1)"));
    assert!(is_invalid(&c, "=IFS(\"x\", 2)"));
}

#[test]
fn switch_returns_the_result_of_the_matching_value() {
    let c = none();
    assert_eq!(
        text(&c, "=SWITCH(2, 1, \"one\", 2, \"two\", 3, \"three\")"),
        "two"
    );
    assert_eq!(
        text(&c, "=SWITCH(9, 1, \"one\", 2, \"two\", \"other\")"),
        "other"
    );
    assert_eq!(number(&c, "=SWITCH(\"B\", \"a\", 1, \"b\", 2)"), 2.0);
    assert_eq!(number(&c, "=SWITCH(1+1, 2, 20, 2, 30)"), 20.0);
}

#[test]
fn switch_compares_with_unit_conversion() {
    let c = none();
    assert_eq!(number(&c, "=SWITCH(100cm, 1m, 10, 99)"), 10.0);
    assert_eq!(number(&c, "=SWITCH(1km, 1m, 1, 1000m, 2, 3)"), 2.0);
    // A case of another dimension or type does not match and is not an error.
    assert_eq!(number(&c, "=SWITCH(1m, 1s, 1, 1m, 2)"), 2.0);
    assert_eq!(number(&c, "=SWITCH(\"a\", 1, 2, \"a\", 3)"), 3.0);
    assert_eq!(number(&c, "=SWITCH(1m, 1, 2, 3)"), 3.0);
    assert_eq!(
        quantity(&c, "=SWITCH(2, 1, 5m, 2, 6kg)"),
        (6.0, "kg".to_string())
    );
}

#[test]
fn switch_without_a_match_or_default_is_not_available() {
    let c = none();
    assert!(is_na(&c, "=SWITCH(5, 1, 2)"));
    assert!(is_na(&c, "=SWITCH(1m, 1s, 2, 1kg, 3)"));
    assert!(is_invalid(&c, "=SWITCH(5, 1)"));
}

#[test]
fn switch_is_lazy() {
    let c = none();
    assert_eq!(number(&c, "=SWITCH(1, 1, 10, 2, 1/0)"), 10.0);
    assert_eq!(number(&c, "=SWITCH(1, 1, 10, 1/0)"), 10.0);
    assert_eq!(number(&c, "=SWITCH(2, 1, 1/0, 2, 20)"), 20.0);
    assert!(is_div0(&c, "=SWITCH(1/0, 1, 2)"));
}

#[test]
fn xor_is_true_for_an_odd_number_of_true_conditions() {
    let c = cells(&[
        ("A1", "1"),
        ("A2", "0"),
        ("A3", "1"),
        ("A4", "'note"),
        ("A5", "7"),
    ]);
    assert_eq!(truth(&c, "=XOR(1)"), 1.0);
    assert_eq!(truth(&c, "=XOR(0)"), 0.0);
    assert_eq!(truth(&c, "=XOR(1, 0)"), 1.0);
    assert_eq!(truth(&c, "=XOR(1, 1)"), 0.0);
    assert_eq!(truth(&c, "=XOR(1, 1, 1)"), 1.0);
    assert_eq!(truth(&c, "=XOR(3>2, 2>3)"), 1.0);
    // Any non-zero number is true, whatever its unit.
    assert_eq!(truth(&c, "=XOR(5m, 0)"), 1.0);
    assert_eq!(truth(&c, "=XOR(1km>500m, 2m>300cm)"), 1.0);
    // Ranges contribute their numeric cells; text cells are skipped.
    assert_eq!(truth(&c, "=XOR(A1:A3)"), 0.0);
    assert_eq!(truth(&c, "=XOR(A1:A5)"), 1.0);
}

#[test]
fn xor_rejects_text_and_propagates_errors() {
    let c = none();
    assert!(is_invalid(&c, "=XOR(\"x\")"));
    assert!(is_invalid(&c, "=XOR()"));
    assert!(is_div0(&c, "=XOR(1, 1/0)"));
}

#[test]
fn iferror_catches_every_error() {
    let c = cells(&[("A1", "#DIV/0!"), ("A2", "#N/A"), ("A3", "4kg")]);
    assert_eq!(number(&c, "=IFERROR(1/0, 9)"), 9.0);
    assert_eq!(text(&c, "=IFERROR(NA(), \"none\")"), "none");
    assert_eq!(number(&c, "=IFERROR(1m > 1s, 9)"), 9.0);
    // Adding across dimensions fails soft, so there is nothing to catch.
    assert_eq!(number(&c, "=IFERROR(1m + 1s, 9)"), 2.0);
    assert_eq!(number(&c, "=IFERROR(SQRT(\"x\"), 9)"), 9.0);
    assert_eq!(number(&c, "=IFERROR(NO_SUCH_FUNCTION(1), 9)"), 9.0);
    assert_eq!(number(&c, "=IFERROR(A1, 9)"), 9.0);
    assert_eq!(number(&c, "=IFERROR(A2 * 2, 9)"), 9.0);
    assert_eq!(quantity(&c, "=IFERROR(A3, 9)"), (4.0, "kg".to_string()));
    assert_eq!(quantity(&c, "=IFERROR(1/0, 3m)"), (3.0, "m".to_string()));
}

#[test]
fn iferror_is_lazy_and_reports_a_failing_fallback() {
    let c = none();
    assert_eq!(quantity(&c, "=IFERROR(5m, 1/0)"), (5.0, "m".to_string()));
    assert!(is_div0(&c, "=IFERROR(NA(), 1/0)"));
    assert!(is_invalid(&c, "=IFERROR(1)"));
}

#[test]
fn iferror_and_ifna_treat_a_blank_cell_as_zero() {
    let c = cells(&[("A1", "")]);
    // As in Excel: a blank cell is not an error.
    assert_eq!(number(&c, "=IFERROR(A1, 9)"), 0.0);
    assert_eq!(number(&c, "=IFERROR(Z99, 9)"), 0.0);
    assert_eq!(number(&c, "=IFNA(A1, 9)"), 0.0);
}

#[test]
fn ifna_catches_only_not_available() {
    let c = cells(&[("A1", "#DIV/0!"), ("A2", "#N/A")]);
    assert_eq!(number(&c, "=IFNA(NA(), 1)"), 1.0);
    assert_eq!(number(&c, "=IFNA(4, 1/0)"), 4.0);
    assert_eq!(quantity(&c, "=IFNA(NA(), 2km)"), (2.0, "km".to_string()));
    assert!(is_div0(&c, "=IFNA(1/0, 1)"));
    assert!(is_invalid(&c, "=IFNA(SQRT(\"x\"), 1)"));
    // A cell whose own formula returned #N/A still counts as #N/A.
    assert_eq!(number(&c, "=IFNA(A2, 2)"), 2.0);
    assert_eq!(number(&c, "=IFNA(A2 + 1, 2)"), 2.0);
    // A cell that failed another way is not caught, and keeps its kind.
    assert!(is_div0(&c, "=IFNA(A1, 2)"));
}

#[test]
fn true_and_false_are_functions_and_literals() {
    let c = none();
    assert_eq!(truth(&c, "=TRUE()"), 1.0);
    assert_eq!(truth(&c, "=FALSE()"), 0.0);
    assert!(value(&c, "=TRUE()").unit.is_dimensionless());
    assert_eq!(number(&c, "=IF(TRUE(), 1, 2)"), 1.0);
    assert_eq!(number(&c, "=IF(FALSE(), 1, 2)"), 2.0);
    assert_eq!(number(&c, "=TRUE() + TRUE"), 2.0);
    assert_eq!(truth(&c, "=XOR(TRUE(), FALSE())"), 1.0);
    assert!(is_invalid(&c, "=TRUE(1)"));
    assert!(is_invalid(&c, "=FALSE(0)"));
}
