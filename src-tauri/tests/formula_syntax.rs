//! Formula syntax: operator precedence, literals, and print/parse round trips.

use unicel_lib::core::formula::{parse_formula, EvalError, EvalResult, Evaluator};
use unicel_lib::core::units::UnitLibrary;

fn eval(formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr =
        parse_formula(formula).unwrap_or_else(|e| panic!("{} did not parse: {}", formula, e));
    Evaluator::new(&library).eval(&expr)
}

fn number(formula: &str) -> f64 {
    eval(formula)
        .unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
        .as_number()
        .unwrap_or_else(|| panic!("{} is not a number", formula))
}

fn boolean(formula: &str) -> bool {
    eval(formula)
        .unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
        .as_bool()
        .unwrap_or_else(|| panic!("{} is not a boolean", formula))
}

fn text(formula: &str) -> String {
    eval(formula)
        .unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
        .as_text()
        .unwrap_or_else(|| panic!("{} is not text", formula))
        .to_string()
}

fn printed(formula: &str) -> String {
    parse_formula(formula).unwrap().to_string()
}

#[test]
fn arithmetic_precedence_matches_excel() {
    assert_eq!(number("=1+2*3"), 7.0);
    assert_eq!(number("=(1+2)*3"), 9.0);
    assert_eq!(number("=2*3^2"), 18.0);
    assert_eq!(number("=2^3^2"), 64.0); // left-associative, as in Excel
    assert_eq!(number("=-2^2"), 4.0); // unary minus binds tighter than ^
    assert_eq!(number("=2^-1"), 0.5);
    assert_eq!(number("=--3"), 3.0);
    assert_eq!(number("=10-4-3"), 3.0);
    assert_eq!(number("=24/4/2"), 3.0);
}

#[test]
fn comparison_operators_return_booleans() {
    assert!(boolean("=3>2"));
    assert!(!boolean("=3<2"));
    assert!(boolean("=2>=2"));
    assert!(!boolean("=2<=1"));
    assert!(boolean("=2=2"));
    assert!(!boolean("=2<>2"));
    // Comparison is the lowest precedence.
    assert!(boolean("=1+1=2"));
    assert_eq!(number("=IF(2*3>5, 10, 20)"), 10.0);
}

#[test]
fn comparisons_convert_units_and_reject_mixed_dimensions() {
    assert!(boolean("=1km>999m"));
    assert!(boolean("=100cm=1m"));
    assert!(matches!(
        eval("=1m>1s"),
        Err(EvalError::IncompatibleUnits { .. })
    ));
}

#[test]
fn text_compares_ignoring_case() {
    assert!(boolean("=\"abc\"=\"ABC\""));
    assert!(boolean("=\"a\"<\"b\""));
    assert!(boolean("=\"a\"<>\"b\""));
}

#[test]
fn ampersand_concatenates_after_arithmetic() {
    assert_eq!(text("=\"a\"&\"b\""), "ab");
    assert_eq!(text("=1+2&\"x\""), "3x");
    assert_eq!(text("=\"total: \"&5m"), "total: 5 m");
    assert!(boolean("=\"a\"&\"b\"=\"ab\""));
}

#[test]
fn boolean_literals() {
    assert!(boolean("=TRUE"));
    assert!(!boolean("=FALSE"));
    assert_eq!(number("=IF(TRUE, 1, 2)"), 1.0);
    assert!(boolean("=AND(TRUE, 2>1)"));
    // In arithmetic a boolean is the number 1 or 0, as in Excel.
    assert_eq!(number("=TRUE+1"), 2.0);
    assert_eq!(number("=(3>2)*5"), 5.0);
}

#[test]
fn percent_postfix_is_a_fraction_with_the_percent_unit() {
    let half = eval("=50%").unwrap();
    assert_eq!(half.as_number(), Some(0.5));
    assert_eq!(half.unit.canonical(), "%");

    // A percentage is a pure multiplier.
    let result = eval("=200m*50%").unwrap();
    assert_eq!(result.as_number(), Some(100.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn power_transforms_units() {
    let area = eval("=(5m)^2").unwrap();
    assert_eq!(area.as_number(), Some(25.0));
    assert!(area.unit.canonical().contains('2'), "{}", area.unit);

    assert!(matches!(
        eval("=2^(1m)"),
        Err(EvalError::InvalidOperation(_))
    ));
}

#[test]
fn unit_literals_do_not_swallow_a_following_reference_or_call() {
    // "m/A1" must be metres divided by a cell, not the unit "m/A".
    assert_eq!(printed("=100m/A1"), "100m / A1");
    assert_eq!(printed("=2m*SUM(A1:A2)"), "2m * SUM(A1:A2)");
    // A real compound unit is still one literal.
    assert_eq!(printed("=50mi/hr"), "50mi/hr");
    assert_eq!(printed("=9.8m/s^2"), "9.8m/s^2");
}

#[test]
fn function_names_may_contain_digits_and_dots() {
    assert_eq!(printed("=LOG10(100)"), "LOG10(100)");
    assert_eq!(printed("=STDEV.S(A1:A3)"), "STDEV.S(A1:A3)");
    assert_eq!(printed("=ATAN2(1, 2)"), "ATAN2(1, 2)");
}

#[test]
fn strings_escape_quotes_by_doubling() {
    assert_eq!(text("=\"say \"\"hi\"\"\""), "say \"hi\"");
    assert_eq!(printed("=\"say \"\"hi\"\"\""), "\"say \"\"hi\"\"\"");
}

#[test]
fn printing_a_formula_gives_text_that_parses_to_the_same_tree() {
    for formula in [
        "=1+2*3",
        "=-A1^2",
        "=A1&\" \"&B1",
        "=IF(A1>=B1, \"big\", \"small\")",
        "=SUM(A1:B10)/COUNT(A1:B10)",
        "=tax_rate*100$",
        "=NOT(TRUE)",
        "=50%",
        "=1km<>999m",
        "=\"quote \"\" inside\"",
        "=ROUND(9.8m/s^2*2s, 1)",
    ] {
        let tree = parse_formula(formula).unwrap();
        let reparsed = parse_formula(&format!("={}", tree))
            .unwrap_or_else(|e| panic!("printed form of {} did not parse: {}", formula, e));
        assert_eq!(tree, reparsed, "round trip changed {}", formula);
    }
}

#[test]
fn a_unit_literal_does_not_swallow_a_following_call_or_name() {
    // Dotted function names and a space before the parenthesis.
    assert_eq!(number("=2m*STDEV(1,2,3)"), 2.0);
    assert_eq!(number("=2m*SUM (1,2)"), 6.0);
    assert_eq!(number("=SUM (1,2)"), 3.0);
    // A compound unit literal still reads as one unit.
    let speed = eval("=50mi/hr").unwrap();
    assert_eq!(speed.unit.canonical(), "mi/hr");
    // The unit stops before a dotted call: this is a product with a
    // function, whatever that function turns out to be.
    let dotted = parse_formula("=2m*STDEV.S(1,2,3)").expect("parses");
    assert!(dotted.to_string().contains("STDEV.S("), "{dotted}");
}

#[test]
fn raising_a_quantity_to_a_power_keeps_its_unit_symbols() {
    let squared = eval("=(2ft)^2").unwrap();
    assert_eq!(squared.as_number(), Some(4.0));
    assert_eq!(squared.unit.canonical(), "ft^2");

    let same = eval("=(2ft)^1").unwrap();
    assert_eq!(same.unit.canonical(), "ft");

    let speed = eval("=(3mi/hr)^2").unwrap();
    assert_eq!(speed.as_number(), Some(9.0));
    assert_eq!(speed.unit.canonical(), "mi^2/hr^2");

    let inverse = eval("=(2ft)^-1").unwrap();
    assert_eq!(inverse.as_number(), Some(0.5));
    assert_eq!(inverse.unit.canonical(), "1/ft");

    let root = eval("=SQRT(4ft*4ft)").unwrap();
    assert_eq!(root.as_number(), Some(4.0));
    assert_eq!(root.unit.canonical(), "ft");

    assert!(eval("=(2m)^0").unwrap().unit.is_dimensionless());
}

#[test]
fn unit_literals_with_exponents_and_several_terms_evaluate() {
    let area = eval("=5m^2").unwrap();
    assert_eq!(area.as_number(), Some(5.0));
    assert_eq!(area.unit.canonical(), "m^2");

    let sum = eval("=5m^2 + 1m^2").unwrap();
    assert_eq!(sum.as_number(), Some(6.0));
    assert_eq!(sum.warning, None);

    let acceleration = eval("=9.8m/s^2").unwrap();
    assert_eq!(acceleration.as_number(), Some(9.8));
    assert_eq!(acceleration.unit.canonical(), "m/s^2");

    // An area divided by a length is a length.
    let side = eval("=10m^2 / 2m").unwrap();
    assert_eq!(side.as_number(), Some(5.0));
    assert_eq!(side.unit.canonical(), "m");

    let root = eval("=SQRT(9ft^2)").unwrap();
    assert_eq!(root.as_number(), Some(3.0));
    assert_eq!(root.unit.canonical(), "ft");
}

#[test]
fn numbers_joined_to_text_read_as_a_person_would_write_them() {
    // Binary noise is not shown: 15 significant digits, as in Excel.
    assert_eq!(text("=\"\" & (0.1 + 0.2)"), "0.3");
    assert_eq!(text("=\"x\" & 1/3"), "x0.333333333333333");
    assert_eq!(text("=\"n=\" & 42"), "n=42");
    // A percentage reads as a percentage, a quantity with its unit.
    assert_eq!(text("=\"rate: \" & 15%"), "rate: 15%");
    assert_eq!(text("=\"\" & 12.5%"), "12.5%");
    assert_eq!(text("=\"length: \" & 5m"), "length: 5 m");
}
