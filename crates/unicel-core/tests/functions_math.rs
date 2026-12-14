//! Math functions: rounding, logarithms, trigonometry, products, integer
//! arithmetic and random numbers. Expected values are Excel's documented
//! results; unit cases follow the engine's unit rules.

// Excel's documented examples round 3.14159 and quote angles to full
// precision; those literals are expected values, not sloppy constants.
#![allow(clippy::approx_constant)]

use std::collections::HashMap;
use std::f64::consts::PI;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::{BaseDimension, Unit, UnitLibrary};

const TOLERANCE: f64 = 1e-9;

/// A sheet-free context backed by a map of cells.
struct MapContext(HashMap<CellAddr, CellContent>);

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }
}

fn cells(entries: &[(&str, u32, CellContent)]) -> MapContext {
    MapContext(
        entries
            .iter()
            .map(|(col, row, content)| (CellAddr::new(*col, *row as usize), content.clone()))
            .collect(),
    )
}

fn plain(value: f64) -> CellContent {
    CellContent::Number(value, Unit::dimensionless())
}

fn metres(value: f64) -> CellContent {
    CellContent::Number(value, Unit::simple("m", BaseDimension::Length))
}

fn seconds(value: f64) -> CellContent {
    CellContent::Number(value, Unit::simple("s", BaseDimension::Time))
}

fn text(value: &str) -> CellContent {
    CellContent::Text(value.to_string())
}

fn eval_with(context: &dyn EvalContext, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr =
        parse_formula(formula).unwrap_or_else(|e| panic!("{} did not parse: {}", formula, e));
    Evaluator::with_context(&library, context).eval(&expr)
}

fn eval(formula: &str) -> Result<EvalResult, EvalError> {
    eval_with(&MapContext(HashMap::new()), formula)
}

fn value(formula: &str) -> EvalResult {
    eval(formula).unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
}

fn number(formula: &str) -> f64 {
    value(formula)
        .as_number()
        .unwrap_or_else(|| panic!("{} is not a number", formula))
}

fn unit(formula: &str) -> String {
    value(formula).unit.canonical().to_string()
}

#[track_caller]
fn assert_close(formula: &str, expected: f64) {
    let actual = number(formula);
    assert!(
        (actual - expected).abs() <= TOLERANCE * expected.abs().max(1.0),
        "{} = {}, expected {}",
        formula,
        actual,
        expected
    );
}

/// A plain-number result: the value matches and there is no unit.
#[track_caller]
fn assert_scalar(formula: &str, expected: f64) {
    assert_close(formula, expected);
    assert!(
        value(formula).unit.is_dimensionless(),
        "{} should be dimensionless, got {}",
        formula,
        unit(formula)
    );
}

/// A result with a unit: the value matches and the unit is `expected_unit`.
#[track_caller]
fn assert_quantity(formula: &str, expected: f64, expected_unit: &str) {
    assert_close(formula, expected);
    assert_eq!(unit(formula), expected_unit, "unit of {}", formula);
}

/// Excel's `#NUM!` / `#VALUE!`.
#[track_caller]
fn assert_invalid(formula: &str) {
    match eval(formula) {
        Err(EvalError::InvalidOperation(_)) => {}
        other => panic!(
            "{} should be an invalid operation, got {:?}",
            formula, other
        ),
    }
}

#[track_caller]
fn assert_div_zero(formula: &str) {
    match eval(formula) {
        Err(EvalError::DivisionByZero) => {}
        other => panic!("{} should be #DIV/0!, got {:?}", formula, other),
    }
}

#[track_caller]
fn assert_incompatible(formula: &str) {
    match eval(formula) {
        Err(EvalError::IncompatibleUnits { .. }) => {}
        other => panic!("{} should be incompatible units, got {:?}", formula, other),
    }
}

// ---------------------------------------------------------------------------
// Rounding family
// ---------------------------------------------------------------------------

#[test]
fn round_is_half_away_from_zero_and_takes_negative_decimals() {
    assert_scalar("=ROUND(2.15, 1)", 2.2);
    assert_scalar("=ROUND(2.149, 1)", 2.1);
    assert_scalar("=ROUND(-1.475, 2)", -1.48);
    assert_scalar("=ROUND(21.5, -1)", 20.0);
    assert_scalar("=ROUND(626.3, -3)", 1000.0);
    assert_scalar("=ROUND(1.98, -1)", 0.0);
    assert_scalar("=ROUND(-50.55, -2)", -100.0);
    assert_scalar("=ROUND(1234, -2)", 1200.0);
    assert_scalar("=ROUND(2.5, 0)", 3.0);
    assert_scalar("=ROUND(-2.5, 0)", -3.0);
    assert_scalar("=ROUND(0.5)", 1.0);
    assert_scalar("=ROUND(-0.5)", -1.0);
    assert_scalar("=ROUND(2.4)", 2.0);
    // Decimal halves that binary floating point stores just below the half.
    assert_scalar("=ROUND(2.675, 2)", 2.68);
    assert_scalar("=ROUND(1.005, 2)", 1.01);
    // Exactly whole after rounding to tens or hundreds.
    assert_eq!(number("=ROUND(1234, -2)"), 1200.0);
    assert_eq!(number("=ROUND(123456789, -4)"), 123460000.0);
    // More places than the number has changes nothing.
    assert_eq!(number("=ROUND(1.25, 400)"), 1.25);
    assert_eq!(number("=ROUND(1.25, -400)"), 0.0);
    assert_eq!(number("=ROUND(0, 2)"), 0.0);
}

#[test]
fn round_keeps_the_unit_and_rejects_bad_arguments() {
    assert_quantity("=ROUND(1234.567m, -2)", 1200.0, "m");
    assert_quantity("=ROUND(2.5m)", 3.0, "m");
    assert_invalid("=ROUND(\"x\", 1)");
    assert_invalid("=ROUND(1.5, \"x\")");
    assert_invalid("=ROUND(1.5, 1m)");
}

#[test]
fn roundup_rounds_away_from_zero() {
    assert_scalar("=ROUNDUP(3.2, 0)", 4.0);
    assert_scalar("=ROUNDUP(76.9, 0)", 77.0);
    assert_scalar("=ROUNDUP(3.14159, 3)", 3.142);
    assert_scalar("=ROUNDUP(-3.14159, 1)", -3.2);
    assert_scalar("=ROUNDUP(31415.92654, -2)", 31500.0);
    assert_scalar("=ROUNDUP(-0.1, 0)", -1.0);
    assert_scalar("=ROUNDUP(0, 2)", 0.0);
    assert_scalar("=ROUNDUP(5, 0)", 5.0);
    assert_scalar("=ROUNDUP(3.2)", 4.0);
    // 0.3 is stored slightly above 0.3 * 10 / 10; it must not become 0.4.
    assert_scalar("=ROUNDUP(0.3, 1)", 0.3);
    assert_scalar("=ROUNDUP(1.1 * 3, 1)", 3.3);
    assert_quantity("=ROUNDUP(3.21m, 1)", 3.3, "m");
    assert_invalid("=ROUNDUP(\"x\", 1)");
    assert_invalid("=ROUNDUP(3.2, 1s)");
}

#[test]
fn rounddown_rounds_toward_zero() {
    assert_scalar("=ROUNDDOWN(3.2, 0)", 3.0);
    assert_scalar("=ROUNDDOWN(76.9, 0)", 76.0);
    assert_scalar("=ROUNDDOWN(3.14159, 3)", 3.141);
    assert_scalar("=ROUNDDOWN(-3.14159, 1)", -3.1);
    assert_scalar("=ROUNDDOWN(31415.92654, -2)", 31400.0);
    assert_scalar("=ROUNDDOWN(-0.9, 0)", 0.0);
    assert_scalar("=ROUNDDOWN(0, 2)", 0.0);
    assert_scalar("=ROUNDDOWN(3.9)", 3.0);
    // 4.35 * 100 is 434.99999999999994 in binary; Excel still answers 4.35.
    assert_scalar("=ROUNDDOWN(4.35, 2)", 4.35);
    assert_quantity("=ROUNDDOWN(3.29m, 1)", 3.2, "m");
    assert_invalid("=ROUNDDOWN(\"x\", 1)");
    assert_invalid("=ROUNDDOWN(3.2, 1s)");
}

#[test]
fn trunc_takes_optional_digits() {
    assert_scalar("=TRUNC(8.9)", 8.0);
    assert_scalar("=TRUNC(-8.9)", -8.0);
    assert_scalar("=TRUNC(0.45)", 0.0);
    assert_scalar("=TRUNC(3.14159, 2)", 3.14);
    assert_scalar("=TRUNC(-3.14159, 2)", -3.14);
    assert_scalar("=TRUNC(1234.5, -2)", 1200.0);
    assert_scalar("=TRUNC(0)", 0.0);
    assert_quantity("=TRUNC(8.97m, 1)", 8.9, "m");
    assert_invalid("=TRUNC(\"x\")");
    assert_invalid("=TRUNC(8.9, 1m)");
    assert_invalid("=TRUNC(1, 2, 3)");
}

#[test]
fn int_rounds_toward_negative_infinity() {
    assert_scalar("=INT(8.9)", 8.0);
    assert_scalar("=INT(-8.9)", -9.0);
    assert_scalar("=INT(0)", 0.0);
    assert_scalar("=INT(-3)", -3.0);
    assert_scalar("=19.5 - INT(19.5)", 0.5);
    assert_quantity("=INT(-8.9m)", -9.0, "m");
    assert_invalid("=INT(\"x\")");
    assert_invalid("=INT(1, 2)");
}

#[test]
fn floor_takes_optional_significance() {
    assert_scalar("=FLOOR(3.7)", 3.0);
    assert_scalar("=FLOOR(-3.2)", -4.0);
    assert_scalar("=FLOOR(3.7, 2)", 2.0);
    assert_scalar("=FLOOR(-2.5, -2)", -2.0);
    assert_scalar("=FLOOR(-2.5, 2)", -4.0);
    assert_scalar("=FLOOR(1.58, 0.1)", 1.5);
    assert_scalar("=FLOOR(0.234, 0.01)", 0.23);
    assert_scalar("=FLOOR(0, 5)", 0.0);
    assert_scalar("=FLOOR(10, 5)", 10.0);
    // 1.2 / 0.1 is 11.999999999999998 in binary; Excel still answers 1.2.
    assert_scalar("=FLOOR(1.2, 0.1)", 1.2);
    // Excel: a positive number with a negative significance is #NUM!,
    // and a zero significance is #DIV/0!.
    assert_invalid("=FLOOR(2.5, -2)");
    assert_div_zero("=FLOOR(2.5, 0)");
    assert_invalid("=FLOOR(\"x\")");
    assert_invalid("=FLOOR(2.5, \"x\")");
}

#[test]
fn floor_converts_significance_to_the_value_unit() {
    assert_quantity("=FLOOR(3.7m)", 3.0, "m");
    assert_quantity("=FLOOR(175cm, 1m)", 100.0, "cm");
    assert_quantity("=FLOOR(7.5m, 2)", 6.0, "m");
    assert_incompatible("=FLOOR(7.5m, 2s)");
}

#[test]
fn ceiling_still_rounds_up_and_ignores_binary_noise() {
    assert_scalar("=CEILING(2.5, 1)", 3.0);
    assert_scalar("=CEILING(-2.5, -2)", -4.0);
    assert_scalar("=CEILING(-2.5, 2)", -2.0);
    assert_scalar("=CEILING(1.5, 0.1)", 1.5);
    assert_scalar("=CEILING(0.234, 0.01)", 0.24);
    // 0.7 / 0.1 is 7.000000000000001 in binary; Excel still answers 0.7.
    assert_scalar("=CEILING(0.7, 0.1)", 0.7);
    assert_quantity("=CEILING(175cm, 1m)", 200.0, "cm");
}

#[test]
fn mround_rounds_to_the_nearest_multiple() {
    assert_scalar("=MROUND(10, 3)", 9.0);
    assert_scalar("=MROUND(-10, -3)", -9.0);
    assert_scalar("=MROUND(1.3, 0.2)", 1.4);
    assert_scalar("=MROUND(7.5, 5)", 10.0); // halves round away from zero
    assert_scalar("=MROUND(-7.5, -5)", -10.0);
    assert_scalar("=MROUND(0, 3)", 0.0);
    assert_scalar("=MROUND(0, -3)", 0.0);
    assert_scalar("=MROUND(10, 0)", 0.0);
    // Excel: #NUM! when value and multiple have different signs.
    assert_invalid("=MROUND(5, -2)");
    assert_invalid("=MROUND(-5, 2)");
    assert_invalid("=MROUND(\"x\", 2)");
    assert_invalid("=MROUND(5, \"x\")");
}

#[test]
fn mround_converts_the_multiple_to_the_value_unit() {
    assert_quantity("=MROUND(10m, 3)", 9.0, "m");
    assert_quantity("=MROUND(260cm, 1m)", 300.0, "cm");
    assert_incompatible("=MROUND(10m, 3s)");
}

#[test]
fn even_and_odd_round_away_from_zero() {
    assert_scalar("=EVEN(1.5)", 2.0);
    assert_scalar("=EVEN(3)", 4.0);
    assert_scalar("=EVEN(2)", 2.0);
    assert_scalar("=EVEN(-1)", -2.0);
    assert_scalar("=EVEN(0)", 0.0);
    assert_scalar("=EVEN(-2.1)", -4.0);
    assert_scalar("=EVEN(0.1)", 2.0);

    assert_scalar("=ODD(1.5)", 3.0);
    assert_scalar("=ODD(3)", 3.0);
    assert_scalar("=ODD(2)", 3.0);
    assert_scalar("=ODD(-1)", -1.0);
    assert_scalar("=ODD(-2)", -3.0);
    assert_scalar("=ODD(0)", 1.0);
    assert_scalar("=ODD(0.5)", 1.0);
    assert_scalar("=ODD(-0.5)", -1.0);

    assert_quantity("=EVEN(1.5m)", 2.0, "m");
    assert_quantity("=ODD(-2m)", -3.0, "m");
    assert_invalid("=EVEN(\"x\")");
    assert_invalid("=ODD(\"x\")");
}

#[test]
fn mod_takes_the_sign_of_the_divisor() {
    assert_scalar("=MOD(3, 2)", 1.0);
    assert_scalar("=MOD(-3, 2)", 1.0);
    assert_scalar("=MOD(3, -2)", -1.0);
    assert_scalar("=MOD(-3, -2)", -1.0);
    assert_scalar("=MOD(6, 3)", 0.0);
    assert_scalar("=MOD(-6, 3)", 0.0);
    assert_scalar("=MOD(0, 5)", 0.0);
    assert_scalar("=MOD(5.5, 2)", 1.5);
    assert_scalar("=MOD(-5.5, 2)", 0.5);
    assert_div_zero("=MOD(3, 0)");
    assert_div_zero("=MOD(3m, 0m)");
    assert_invalid("=MOD(\"x\", 2)");
}

#[test]
fn mod_keeps_the_dividend_unit_and_converts_the_divisor() {
    assert_quantity("=MOD(250cm, 1m)", 50.0, "cm");
    assert_quantity("=MOD(-250cm, 1m)", 50.0, "cm");
    assert_quantity("=MOD(7m, 2m)", 1.0, "m");
    assert_incompatible("=MOD(7m, 2s)");
}

// ---------------------------------------------------------------------------
// Exponentials and logarithms
// ---------------------------------------------------------------------------

#[test]
fn exp_and_logarithms_match_excel() {
    assert_scalar("=EXP(1)", std::f64::consts::E);
    assert_scalar("=EXP(2)", 7.38905609893065);
    assert_scalar("=EXP(0)", 1.0);
    assert_scalar("=EXP(-1)", 0.36787944117144233);

    assert_scalar("=LN(86)", 4.454347296253507);
    assert_scalar("=LN(2.7182818)", 0.9999999895305024);
    assert_scalar("=LN(EXP(3))", 3.0);
    assert_scalar("=LN(1)", 0.0);

    assert_scalar("=LOG(10)", 1.0);
    assert_scalar("=LOG(8, 2)", 3.0);
    assert_scalar("=LOG(86, 2.7182818)", 4.454347342862932);
    assert_scalar("=LOG(100)", 2.0);
    assert_scalar("=LOG(0.001)", -3.0);
    assert_scalar("=LOG(4, 0.5)", -2.0);
    assert_eq!(number("=LOG(8, 2)"), 3.0);
    assert_eq!(number("=LOG(1000)"), 3.0);

    assert_scalar("=LOG10(86)", 1.9344984512435677);
    assert_scalar("=LOG10(10)", 1.0);
    assert_scalar("=LOG10(100000)", 5.0);
    assert_scalar("=LOG10(0.00001)", -5.0);
}

#[test]
fn logarithms_of_non_positive_numbers_are_errors() {
    for formula in [
        "=LN(0)",
        "=LN(-1)",
        "=LOG(0)",
        "=LOG(-1)",
        "=LOG(8, 0)",
        "=LOG(8, -2)",
        "=LOG10(0)",
        "=LOG10(-10)",
        "=EXP(1000)", // overflows: Excel's #NUM!
        "=EXP(\"x\")",
        "=LN(\"x\")",
        "=LOG(\"x\")",
        "=LOG10(\"x\")",
    ] {
        assert_invalid(formula);
    }
    // Excel: LOG with base 1 divides by LN(1) = 0.
    assert_div_zero("=LOG(8, 1)");
}

#[test]
fn exponentials_and_logarithms_reject_units() {
    for formula in [
        "=EXP(1m)",
        "=LN(10m)",
        "=LOG(100m)",
        "=LOG(100, 10m)",
        "=LOG10(100s)",
    ] {
        assert_invalid(formula);
    }
    // A ratio of like quantities is a pure number and is accepted.
    assert_scalar("=LOG10(1000m / 10m)", 2.0);
}

// ---------------------------------------------------------------------------
// Trigonometry
// ---------------------------------------------------------------------------

#[test]
fn pi_and_angle_conversions() {
    assert_scalar("=PI()", PI);
    assert_scalar("=PI()/2", 1.5707963267948966);
    assert_scalar("=DEGREES(PI())", 180.0);
    assert_scalar("=DEGREES(0)", 0.0);
    assert_scalar("=RADIANS(270)", 4.71238898038469);
    assert_scalar("=RADIANS(-180)", -PI);
    assert_invalid("=PI(1)");
    assert_invalid("=DEGREES(1m)");
    assert_invalid("=RADIANS(90m)");
    assert_invalid("=DEGREES(\"x\")");
    assert_invalid("=RADIANS(\"x\")");
}

#[test]
fn trigonometric_functions_take_radians() {
    assert_scalar("=SIN(PI())", 0.0);
    assert_scalar("=SIN(PI()/2)", 1.0);
    assert_scalar("=SIN(30*PI()/180)", 0.5);
    assert_scalar("=SIN(RADIANS(30))", 0.5);
    assert_scalar("=SIN(-PI()/2)", -1.0);
    assert_scalar("=COS(1.047)", 0.5001710745970701);
    assert_scalar("=COS(60*PI()/180)", 0.5);
    assert_scalar("=COS(0)", 1.0);
    assert_scalar("=TAN(0.785)", 0.9992039901050427);
    assert_scalar("=TAN(45*PI()/180)", 1.0);
    assert_scalar("=TAN(0)", 0.0);

    for formula in [
        "=SIN(1m)",
        "=COS(1s)",
        "=TAN(1m)",
        "=SIN(\"x\")",
        "=COS(\"x\")",
        "=TAN(\"x\")",
        "=SIN()",
        "=COS(1, 2)",
    ] {
        assert_invalid(formula);
    }
}

#[test]
fn inverse_trigonometric_functions_return_radians() {
    assert_scalar("=ASIN(-0.5)", -0.5235987755982989);
    assert_scalar("=ASIN(-0.5)*180/PI()", -30.0);
    assert_scalar("=DEGREES(ASIN(-0.5))", -30.0);
    assert_scalar("=ASIN(1)", PI / 2.0);
    assert_scalar("=ACOS(-0.5)", 2.0943951023931957);
    assert_scalar("=ACOS(-0.5)*180/PI()", 120.0);
    assert_scalar("=ACOS(1)", 0.0);
    assert_scalar("=ATAN(1)", 0.7853981633974483);
    assert_scalar("=ATAN(1)*180/PI()", 45.0);
    assert_scalar("=ATAN(0)", 0.0);
    assert_scalar("=ATAN(-1)", -PI / 4.0);

    for formula in [
        "=ASIN(1.5)",
        "=ASIN(-2)",
        "=ACOS(1.0001)",
        "=ACOS(-2)",
        "=ASIN(0.5m)",
        "=ACOS(0.5m)",
        "=ATAN(1m)",
        "=ASIN(\"x\")",
        "=ACOS(\"x\")",
        "=ATAN(\"x\")",
    ] {
        assert_invalid(formula);
    }
}

#[test]
fn atan2_uses_excel_argument_order() {
    assert_scalar("=ATAN2(1, 1)", 0.7853981633974483);
    assert_scalar("=ATAN2(-1, -1)", -2.356194490192345);
    assert_scalar("=ATAN2(-1, -1)*180/PI()", -135.0);
    assert_scalar("=DEGREES(ATAN2(-1, -1))", -135.0);
    // x first: the point (0, 1) is straight up, (1, 0) is along the x-axis.
    assert_scalar("=ATAN2(0, 1)", PI / 2.0);
    assert_scalar("=ATAN2(1, 0)", 0.0);
    assert_scalar("=ATAN2(-1, 0)", PI);
    assert_scalar("=ATAN2(0, -1)", -PI / 2.0);
    // Excel: #DIV/0! at the origin.
    assert_div_zero("=ATAN2(0, 0)");
    assert_invalid("=ATAN2(1m, 1)");
    assert_invalid("=ATAN2(1, 1m)");
    assert_invalid("=ATAN2(\"x\", 1)");
    assert_invalid("=ATAN2(1)");
}

// ---------------------------------------------------------------------------
// Products
// ---------------------------------------------------------------------------

#[test]
fn product_multiplies_values_and_numeric_cells() {
    let context = cells(&[
        ("A", 1, plain(5.0)),
        ("A", 2, plain(15.0)),
        ("A", 3, plain(30.0)),
        ("A", 4, text("note")),
        ("B", 1, text("only text")),
    ]);
    let product = |formula: &str| eval_with(&context, formula).unwrap().as_number().unwrap();
    assert_eq!(product("=PRODUCT(A1:A3)"), 2250.0);
    assert_eq!(product("=PRODUCT(A1:A3, 2)"), 4500.0);
    assert_eq!(product("=PRODUCT(A1:A5)"), 2250.0); // text and blanks are skipped
    assert_eq!(product("=PRODUCT(B1:B3)"), 0.0); // nothing numeric: 0, like Excel
    assert_scalar("=PRODUCT(2, 3, 4)", 24.0);
    assert_scalar("=PRODUCT(7)", 7.0);
    assert_scalar("=PRODUCT(-2, 3)", -6.0);
    assert_scalar("=PRODUCT(5, 0)", 0.0);
    assert_invalid("=PRODUCT(2, \"x\")");
    assert_invalid("=PRODUCT(\"x\")");
    assert_invalid("=PRODUCT()");
}

#[test]
fn product_multiplies_units() {
    assert_quantity("=PRODUCT(2m, 3m)", 6.0, "m^2");
    assert_quantity("=PRODUCT(2m, 3)", 6.0, "m");
    assert_eq!(unit("=PRODUCT(2m, 3m)"), unit("=2m * 3m"));
    assert_eq!(unit("=PRODUCT(2m, 3m, 4m)"), unit("=2m * 3m * 4m"));
    assert_eq!(unit("=PRODUCT(10m, 2s)"), unit("=10m * 2s"));
    // Units cancel exactly as they do with the operator.
    let speed_time = value("=PRODUCT(50mi/hr, 2hr)");
    assert_eq!(speed_time, value("=50mi/hr * 2hr"));
    assert_eq!(speed_time.as_number(), Some(100.0));

    let context = cells(&[("A", 1, metres(2.0)), ("A", 2, metres(5.0))]);
    let area = eval_with(&context, "=PRODUCT(A1:A2)").unwrap();
    assert_eq!(area.as_number(), Some(10.0));
    assert_eq!(area.unit.canonical(), "m^2");
}

#[test]
fn sumproduct_multiplies_ranges_cell_by_cell() {
    // Excel's documented example: {3,4;8,6;1,9} with {2,7;6,7;5,3} is 156.
    let context = cells(&[
        ("A", 1, plain(3.0)),
        ("B", 1, plain(4.0)),
        ("A", 2, plain(8.0)),
        ("B", 2, plain(6.0)),
        ("A", 3, plain(1.0)),
        ("B", 3, plain(9.0)),
        ("D", 1, plain(2.0)),
        ("E", 1, plain(7.0)),
        ("D", 2, plain(6.0)),
        ("E", 2, plain(7.0)),
        ("D", 3, plain(5.0)),
        ("E", 3, plain(3.0)),
        ("G", 1, plain(1.0)),
        ("G", 2, text("n/a")),
        // G3 is blank
    ]);
    let sumproduct = |formula: &str| eval_with(&context, formula).unwrap();
    assert_eq!(
        sumproduct("=SUMPRODUCT(A1:B3, D1:E3)").as_number(),
        Some(156.0)
    );
    assert_eq!(sumproduct("=SUMPRODUCT(A1:A3)").as_number(), Some(12.0));
    assert_eq!(
        sumproduct("=SUMPRODUCT(A1:A3, B1:B3, D1:D3)").as_number(),
        Some(3.0 * 4.0 * 2.0 + 8.0 * 6.0 * 6.0 + 9.0 * 5.0)
    );
    // Text and blank cells count as 0.
    assert_eq!(
        sumproduct("=SUMPRODUCT(A1:A3, G1:G3)").as_number(),
        Some(3.0)
    );
    assert_eq!(sumproduct("=SUMPRODUCT(G2:G3)").as_number(), Some(0.0));
    assert!(sumproduct("=SUMPRODUCT(G2:G3)").unit.is_dimensionless());
    // Single values are 1 x 1 ranges.
    assert_eq!(sumproduct("=SUMPRODUCT(3, 4)").as_number(), Some(12.0));

    // Ranges of different shapes are Excel's #VALUE!, even with equal counts.
    for formula in [
        "=SUMPRODUCT(A1:A3, D1:D2)",
        "=SUMPRODUCT(A1:B3, D1:D3)",
        "=SUMPRODUCT(A1:C1, A1:A3)",
        "=SUMPRODUCT(A1:A3, 2)",
    ] {
        assert!(
            matches!(
                eval_with(&context, formula),
                Err(EvalError::InvalidOperation(_))
            ),
            "{} should be rejected",
            formula
        );
    }
    assert_invalid("=SUMPRODUCT()");
}

#[test]
fn sumproduct_multiplies_units_then_sums_in_the_first_product_unit() {
    let km = Unit::simple("km", BaseDimension::Length);
    let context = cells(&[
        ("A", 1, metres(2.0)),
        ("A", 2, metres(3.0)),
        ("B", 1, seconds(10.0)),
        ("B", 2, seconds(20.0)),
        ("C", 1, plain(4.0)),
        ("C", 2, plain(5.0)),
        ("D", 1, metres(500.0)),
        ("D", 2, CellContent::Number(1.0, km)),
    ]);
    // Quantity times a plain weight keeps the quantity's unit.
    let weighted = eval_with(&context, "=SUMPRODUCT(A1:A2, C1:C2)").unwrap();
    assert_eq!(weighted.as_number(), Some(23.0));
    assert_eq!(weighted.unit.canonical(), "m");

    // Two quantities give the product unit, the same one `*` gives.
    let metre_seconds = eval_with(&context, "=SUMPRODUCT(A1:A2, B1:B2)").unwrap();
    assert_eq!(metre_seconds.as_number(), Some(80.0));
    assert_eq!(
        metre_seconds.unit.canonical(),
        eval_with(&context, "=A1 * B1").unwrap().unit.canonical()
    );

    // Products in different units of one dimension are converted to the
    // first product's unit: 500 m * 4 + 1 km * 5 = 2000 m + 5000 m.
    let mixed = eval_with(&context, "=SUMPRODUCT(D1:D2, C1:C2)").unwrap();
    assert_eq!(mixed.as_number(), Some(7000.0));
    assert_eq!(mixed.unit.canonical(), "m");
}

#[test]
fn sumsq_adds_squares() {
    assert_scalar("=SUMSQ(3, 4)", 25.0);
    assert_scalar("=SUMSQ(-3)", 9.0);
    assert_scalar("=SUMSQ(0)", 0.0);
    assert_scalar("=SUMSQ(1, 2, 3)", 14.0);

    let context = cells(&[
        ("A", 1, plain(3.0)),
        ("A", 2, text("skip")),
        ("A", 3, plain(4.0)),
    ]);
    let squares = eval_with(&context, "=SUMSQ(A1:A3)").unwrap();
    assert_eq!(squares.as_number(), Some(25.0));
    // A range with nothing numeric sums to 0.
    assert_eq!(
        eval_with(&context, "=SUMSQ(B1:B3)").unwrap().as_number(),
        Some(0.0)
    );

    assert_invalid("=SUMSQ(3, \"x\")");
    assert_invalid("=SUMSQ()");
}

#[test]
fn sumsq_squares_the_first_value_unit() {
    assert_quantity("=SUMSQ(3m, 4m)", 25.0, "m^2");
    assert_eq!(unit("=SUMSQ(3m, 4m)"), unit("=3m * 3m"));
    // 100 cm is converted to 1 m before squaring.
    assert_quantity("=SUMSQ(2m, 100cm)", 5.0, "m^2");
    assert_quantity("=SQRT(SUMSQ(3m, 4m))", 5.0, "m");
}

#[test]
fn quotient_is_the_integer_part_of_a_division() {
    assert_scalar("=QUOTIENT(5, 2)", 2.0);
    assert_scalar("=QUOTIENT(4.5, 3.1)", 1.0);
    assert_scalar("=QUOTIENT(-10, 3)", -3.0);
    assert_scalar("=QUOTIENT(10, -3)", -3.0);
    assert_scalar("=QUOTIENT(0, 3)", 0.0);
    assert_scalar("=QUOTIENT(1, 3)", 0.0);
    assert_div_zero("=QUOTIENT(5, 0)");
    assert_div_zero("=QUOTIENT(5m, 0s)");
    assert_invalid("=QUOTIENT(\"x\", 2)");
    assert_invalid("=QUOTIENT(5, \"x\")");
    assert_invalid("=QUOTIENT(5)");
}

#[test]
fn quotient_divides_units() {
    // Like units cancel.
    assert_scalar("=QUOTIENT(7m, 2m)", 3.0);
    // Across scales the quotient is exactly what `/` gives, truncated.
    let probe = value("=QUOTIENT(1km, 300m)");
    let divided = value("=1km / 300m");
    assert_eq!(probe.as_number(), divided.as_number().map(f64::trunc));
    assert_eq!(probe.unit, divided.unit);
    assert_quantity("=QUOTIENT(7m, 2)", 3.0, "m");
    let speed = value("=QUOTIENT(7m, 2s)");
    assert_eq!(speed.as_number(), Some(3.0));
    assert_eq!(speed.unit.canonical(), unit("=7m / 2s"));
}

// ---------------------------------------------------------------------------
// Integer arithmetic
// ---------------------------------------------------------------------------

#[test]
fn gcd_and_lcm_match_excel() {
    assert_scalar("=GCD(5, 2)", 1.0);
    assert_scalar("=GCD(24, 36)", 12.0);
    assert_scalar("=GCD(7, 1)", 1.0);
    assert_scalar("=GCD(5, 0)", 5.0);
    assert_scalar("=GCD(0, 0)", 0.0);
    assert_scalar("=GCD(12)", 12.0);
    assert_scalar("=GCD(24.9, 36.7)", 12.0); // truncated to 24 and 36
    assert_scalar("=GCD(12, 18, 30)", 6.0);

    assert_scalar("=LCM(5, 2)", 10.0);
    assert_scalar("=LCM(24, 36)", 72.0);
    assert_scalar("=LCM(4)", 4.0);
    assert_scalar("=LCM(3, 0)", 0.0);
    assert_scalar("=LCM(4.9, 6.2)", 12.0);
    assert_scalar("=LCM(2, 3, 4)", 12.0);

    let context = cells(&[
        ("A", 1, plain(24.0)),
        ("A", 2, plain(36.0)),
        ("A", 3, text("skip")),
        ("B", 1, metres(4.0)),
    ]);
    let whole = |formula: &str| eval_with(&context, formula).unwrap().as_number().unwrap();
    assert_eq!(whole("=GCD(A1:A3)"), 12.0);
    assert_eq!(whole("=GCD(A1:A3, 8)"), 4.0);
    assert_eq!(whole("=LCM(A1:A3)"), 72.0);
    assert_eq!(whole("=LCM(A1:A3, 5)"), 360.0);
    assert!(matches!(
        eval_with(&context, "=GCD(A1:B1)"),
        Err(EvalError::InvalidOperation(_))
    ));
    assert!(matches!(
        eval_with(&context, "=LCM(A1:B1)"),
        Err(EvalError::InvalidOperation(_))
    ));
}

#[test]
fn gcd_and_lcm_reject_negatives_units_and_text() {
    for formula in [
        "=GCD(-5, 2)",
        "=GCD(5, -2)",
        "=LCM(-5, 2)",
        "=LCM(5, -2)",
        "=GCD(4m, 6m)",
        "=LCM(4m, 6m)",
        "=GCD(4, \"x\")",
        "=LCM(4, \"x\")",
        "=GCD()",
        "=LCM()",
        // Too large to hold exactly.
        "=GCD(2^53, 2)",
        "=LCM(94906267, 94906249, 94906247)",
    ] {
        assert_invalid(formula);
    }
}

#[test]
fn fact_matches_excel() {
    assert_scalar("=FACT(5)", 120.0);
    assert_scalar("=FACT(1.9)", 1.0); // truncated
    assert_scalar("=FACT(0)", 1.0);
    assert_scalar("=FACT(1)", 1.0);
    assert_scalar("=FACT(10)", 3628800.0);
    assert_scalar("=FACT(20)", 2432902008176640000.0);
    let largest = number("=FACT(170)");
    assert!(largest.is_finite());
    assert!((largest / 7.257415615307994e306 - 1.0).abs() < 1e-12);
    assert_scalar("=FACT(170.9)/FACT(170)", 1.0);

    assert_invalid("=FACT(-1)");
    assert_invalid("=FACT(171)");
    assert_invalid("=FACT(5m)");
    assert_invalid("=FACT(\"x\")");
    assert_invalid("=FACT()");
}

#[test]
fn combin_matches_excel() {
    assert_scalar("=COMBIN(8, 2)", 28.0);
    assert_scalar("=COMBIN(5, 0)", 1.0);
    assert_scalar("=COMBIN(5, 5)", 1.0);
    assert_scalar("=COMBIN(0, 0)", 1.0);
    assert_scalar("=COMBIN(10, 3)", 120.0);
    assert_scalar("=COMBIN(8.9, 2.9)", 28.0); // truncated
    assert_eq!(number("=COMBIN(52, 5)"), 2598960.0);
    assert_eq!(number("=COMBIN(49, 6)"), 13983816.0);
    assert_eq!(number("=COMBIN(100, 98)"), 4950.0);
    // Large but finite, and quick even when number is huge.
    assert_scalar("=COMBIN(1000000, 2)", 499999500000.0);
    assert_close("=COMBIN(100, 50)", 1.0089134454556419e29);

    assert_invalid("=COMBIN(2, 3)");
    assert_invalid("=COMBIN(-1, 0)");
    assert_invalid("=COMBIN(5, -1)");
    assert_invalid("=COMBIN(100000, 50000)"); // overflows: Excel's #NUM!
    assert_invalid("=COMBIN(8m, 2)");
    assert_invalid("=COMBIN(8, 2m)");
    assert_invalid("=COMBIN(\"x\", 2)");
    assert_invalid("=COMBIN(8)");
}

// ---------------------------------------------------------------------------
// Random numbers
// ---------------------------------------------------------------------------

#[test]
fn rand_is_in_the_unit_interval_and_varies() {
    let draws: Vec<f64> = (0..2000).map(|_| number("=RAND()")).collect();
    assert!(draws.iter().all(|x| (0.0..1.0).contains(x)));
    assert!(draws.windows(2).any(|pair| pair[0] != pair[1]));
    // Spread over the interval, not stuck in one corner.
    let mean = draws.iter().sum::<f64>() / draws.len() as f64;
    assert!((0.4..0.6).contains(&mean), "mean of RAND() was {}", mean);
    assert!(draws.iter().any(|&x| x < 0.1));
    assert!(draws.iter().any(|&x| x > 0.9));
    assert!(value("=RAND()").unit.is_dimensionless());
    assert_invalid("=RAND(1)");
}

#[test]
fn randbetween_returns_whole_numbers_within_inclusive_bounds() {
    let mut seen = [false; 6];
    for _ in 0..2000 {
        let draw = number("=RANDBETWEEN(1, 6)");
        assert_eq!(draw.fract(), 0.0);
        assert!(
            (1.0..=6.0).contains(&draw),
            "RANDBETWEEN(1, 6) gave {}",
            draw
        );
        seen[draw as usize - 1] = true;
    }
    assert!(seen.iter().all(|&hit| hit), "every face should come up");

    for _ in 0..200 {
        let draw = number("=RANDBETWEEN(-3, -1)");
        assert!((-3.0..=-1.0).contains(&draw) && draw.fract() == 0.0);
        // Only whole numbers inside fractional bounds can come out.
        let draw = number("=RANDBETWEEN(1.5, 3.5)");
        assert!(draw == 2.0 || draw == 3.0);
    }
    assert_scalar("=RANDBETWEEN(4, 4)", 4.0);
    assert_scalar("=RANDBETWEEN(0, 0)", 0.0);

    assert_invalid("=RANDBETWEEN(5, 1)");
    assert_invalid("=RANDBETWEEN(1.2, 1.8)"); // no whole number in between
    assert_invalid("=RANDBETWEEN(\"x\", 5)");
    assert_invalid("=RANDBETWEEN(1, \"x\")");
    assert_invalid("=RANDBETWEEN(1)");
}

#[test]
fn randbetween_keeps_the_unit_of_its_bounds() {
    for _ in 0..200 {
        let draw = value("=RANDBETWEEN(1m, 3m)");
        let metres = draw.as_number().unwrap();
        assert!((1.0..=3.0).contains(&metres) && metres.fract() == 0.0);
        assert_eq!(draw.unit.canonical(), "m");

        // The top bound is converted to the bottom bound's unit.
        let draw = value("=RANDBETWEEN(100cm, 2m)");
        let centimetres = draw.as_number().unwrap();
        assert!((100.0..=200.0).contains(&centimetres) && centimetres.fract() == 0.0);
        assert_eq!(draw.unit.canonical(), "cm");
    }
    assert_incompatible("=RANDBETWEEN(1m, 5s)");
}

// ---------------------------------------------------------------------------
// Through a sheet
// ---------------------------------------------------------------------------

#[test]
fn math_functions_work_on_sheet_cells() {
    use unicel_lib::core::cell::Cell;
    use unicel_lib::core::table::Sheet;

    let mut sheet = Sheet::new();
    let metre = Unit::simple("m", BaseDimension::Length);
    sheet
        .set(CellAddr::new("A", 1), Cell::new(2.5, metre.clone()))
        .unwrap();
    sheet
        .set(CellAddr::new("A", 2), Cell::new(4.0, metre))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 1), Cell::new(3.0, Unit::dimensionless()))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 2), Cell::new(2.0, Unit::dimensionless()))
        .unwrap();

    let (total, unit) = sheet.evaluate_formula("=SUMPRODUCT(A1:A2, B1:B2)").unwrap();
    assert_eq!(total.as_number(), Some(15.5));
    assert_eq!(unit.canonical(), "m");

    let (area, unit) = sheet.evaluate_formula("=PRODUCT(A1:A2)").unwrap();
    assert_eq!(area.as_number(), Some(10.0));
    assert_eq!(unit.canonical(), "m^2");

    let (rounded, unit) = sheet.evaluate_formula("=ROUNDUP(A1, 0)").unwrap();
    assert_eq!(rounded.as_number(), Some(3.0));
    assert_eq!(unit.canonical(), "m");
}
