//! Financial functions: Excel's documented results, the rate = 0 special
//! case, unit handling and failure to converge.

use std::collections::HashMap;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::{Unit, UnitLibrary};

struct MapContext(HashMap<CellAddr, CellContent>);

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }
}

fn eval(formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr = parse_formula(formula).expect("formula parses");
    Evaluator::new(&library).eval(&expr)
}

fn eval_with(context: &dyn EvalContext, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr = parse_formula(formula).expect("formula parses");
    Evaluator::with_context(&library, context).eval(&expr)
}

/// A column of cash flows in A1, A2, ... with the given unit.
fn column(values: &[f64], unit: &Unit) -> MapContext {
    MapContext(
        values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                (
                    CellAddr::new("A", i + 1),
                    CellContent::Number(*v, unit.clone()),
                )
            })
            .collect(),
    )
}

fn number(formula: &str) -> f64 {
    let result = eval(formula).unwrap_or_else(|e| panic!("{formula}: {e}"));
    assert!(
        result.unit.is_dimensionless(),
        "{formula}: unexpected unit {}",
        result.unit
    );
    result.as_number().expect("a number")
}

fn assert_close(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: got {actual}, expected {expected}"
    );
}

/// Assert a plain-number formula matches Excel to the cent.
fn assert_cents(formula: &str, expected: f64) {
    assert_close(number(formula), expected, 0.005, formula);
}

fn assert_num_error(formula: &str) {
    assert!(
        matches!(eval(formula), Err(EvalError::InvalidOperation(_))),
        "{formula}: expected an invalid-operation error, got {:?}",
        eval(formula)
    );
}

fn dollars() -> Unit {
    eval("=$1").unwrap().unit
}

#[test]
fn pmt_matches_excel() {
    assert_cents("=PMT(0.08/12, 10, 10000)", -1037.03);
    assert_cents("=PMT(0.08/12, 10, 10000, 0, 1)", -1030.16);
    // Saving 50,000 over 18 years at 6%.
    assert_cents("=PMT(0.06/12, 18*12, 0, 50000)", -129.08);
}

#[test]
fn pv_and_fv_match_excel() {
    assert_cents("=PV(0.08/12, 240, 500)", -59777.15);
    assert_cents("=FV(0.06/12, 10, -200, -500, 1)", 2581.40);
    assert_cents("=FV(0.12/12, 12, -1000)", 12682.50);
    assert_cents("=FV(0.11/12, 35, -2000, 0, 1)", 82846.25);
    // PV and FV are inverses of each other.
    assert_cents("=PV(0.06/12, 10, -200, 2581.40, 1)", -500.0);
}

#[test]
fn npv_matches_excel() {
    assert_cents("=NPV(0.1, -10000, 3000, 4200, 6800)", 1188.44);
    assert_cents("=NPV(10%, -10000, 3000, 4200, 6800)", 1188.44);

    let flows = column(&[-10000.0, 3000.0, 4200.0, 6800.0], &Unit::dimensionless());
    let result = eval_with(&flows, "=NPV(0.1, A1:A4)").unwrap();
    assert_close(
        result.as_number().unwrap(),
        1188.44,
        0.005,
        "NPV of a range",
    );
    assert!(matches!(
        eval("=NPV(-1, 100, 200)"),
        Err(EvalError::DivisionByZero)
    ));
}

#[test]
fn irr_matches_excel() {
    let flows = column(
        &[-70000.0, 12000.0, 15000.0, 18000.0, 21000.0, 26000.0],
        &Unit::dimensionless(),
    );
    let irr = |formula: &str| eval_with(&flows, formula).unwrap().as_number().unwrap();
    assert_close(irr("=IRR(A1:A6)"), 0.086631, 1e-6, "five years");
    assert_close(irr("=IRR(A1:A5)"), -0.021245, 1e-6, "four years");
    assert_close(irr("=IRR(A1:A3, -10%)"), -0.443507, 1e-6, "two years");
    // The result does not depend on a reasonable guess.
    assert_close(irr("=IRR(A1:A6, 0.9)"), 0.086631, 1e-6, "far guess");
}

#[test]
fn irr_ignores_the_currency_of_its_cash_flows() {
    let flows = column(
        &[-70000.0, 12000.0, 15000.0, 18000.0, 21000.0, 26000.0],
        &dollars(),
    );
    let result = eval_with(&flows, "=IRR(A1:A6)").unwrap();
    assert!(result.unit.is_dimensionless());
    assert_close(result.as_number().unwrap(), 0.086631, 1e-6, "IRR of $");
}

#[test]
fn irr_without_a_sign_change_is_an_error() {
    let flows = column(&[100.0, 200.0, 300.0], &Unit::dimensionless());
    assert!(matches!(
        eval_with(&flows, "=IRR(A1:A3)"),
        Err(EvalError::InvalidOperation(_))
    ));
}

#[test]
fn nper_matches_excel() {
    assert_close(
        number("=NPER(0.12/12, -100, -1000, 10000, 1)"),
        59.6738657,
        1e-6,
        "NPER due",
    );
    assert_close(
        number("=NPER(0.12/12, -100, -1000, 10000)"),
        60.0821229,
        1e-6,
        "NPER",
    );
    assert_close(
        number("=NPER(0.12/12, -100, -1000)"),
        -9.57859404,
        1e-6,
        "NPER no fv",
    );
    // Payments that never cover the interest.
    assert_num_error("=NPER(0.1, -50, 1000)");
}

#[test]
fn rate_matches_excel() {
    assert_close(number("=RATE(48, -200, 8000)"), 0.00770147, 1e-7, "RATE");
    assert_close(
        number("=RATE(48, -200, 8000) * 12"),
        0.0924177,
        1e-6,
        "annual RATE",
    );
    // Consistent with PMT, with payments at the start of the period too.
    assert_close(
        number("=RATE(36, PMT(0.015, 36, 5000, -300, 1), 5000, -300, 1)"),
        0.015,
        1e-8,
        "RATE inverts PMT",
    );
    assert_close(
        number("=RATE(10, 0, -1000, 2000)"),
        2f64.powf(0.1) - 1.0,
        1e-9,
        "RATE without payments",
    );
}

#[test]
fn rate_that_does_not_converge_is_an_error() {
    // Receiving a loan and receiving every payment: no rate balances it.
    assert_num_error("=RATE(10, 100, 1000)");
    assert_num_error("=RATE(0, -100, 1000)");
}

#[test]
fn ipmt_and_ppmt_match_excel() {
    assert_cents("=IPMT(0.1/12, 1, 36, 8000)", -66.67);
    assert_cents("=IPMT(0.1, 3, 3, 8000)", -292.45);
    assert_cents("=PPMT(0.1/12, 1, 24, 2000)", -75.62);
    assert_cents("=PPMT(0.08, 10, 10, 200000)", -27598.05);
    // Payments at the start of the period: no interest in the first one.
    assert_cents("=IPMT(0.1/12, 1, 36, 8000, 0, 1)", 0.0);
    // Interest and principal add up to the payment.
    assert_close(
        number("=IPMT(0.07/12, 5, 60, 20000, 0, 1) + PPMT(0.07/12, 5, 60, 20000, 0, 1)"),
        number("=PMT(0.07/12, 60, 20000, 0, 1)"),
        1e-9,
        "IPMT + PPMT",
    );
    assert_num_error("=IPMT(0.1, 0, 3, 8000)");
    assert_num_error("=PPMT(0.1, 4, 3, 8000)");
}

#[test]
fn zero_rate_is_handled_as_a_special_case() {
    assert_cents("=PMT(0, 10, 1000)", -100.0);
    assert_cents("=PMT(0, 10, 1000, 500)", -150.0);
    assert_cents("=FV(0, 10, -100, -500)", 1500.0);
    assert_cents("=PV(0, 10, -100)", 1000.0);
    assert_cents("=NPER(0, -100, 1000)", 10.0);
    assert_cents("=IPMT(0, 1, 10, 1000)", 0.0);
    assert_cents("=PPMT(0, 1, 10, 1000)", -100.0);
    assert_close(number("=RATE(10, -100, 1000)"), 0.0, 1e-9, "RATE of zero");
    assert_cents("=NPV(0, 100, 200)", 300.0);
    assert!(matches!(
        eval("=NPER(0, 0, 1000)"),
        Err(EvalError::DivisionByZero)
    ));
    assert_num_error("=PMT(0, 0, 1000)");
    assert_num_error("=PMT(0.05, 0, 1000)");
}

#[test]
fn money_results_keep_the_money_unit() {
    for (formula, expected) in [
        ("=PMT(0.08/12, 10, $10000)", -1037.03),
        ("=PMT(8%/12, 10, $10000, $0, 1)", -1030.16),
        ("=PV(0.08/12, 240, $500)", -59777.15),
        ("=FV(0.06/12, 10, -$200, -$500, 1)", 2581.40),
        ("=NPV(10%, -$10000, $3000, $4200, $6800)", 1188.44),
        ("=IPMT(0.1/12, 1, 36, $8000)", -66.67),
        ("=PPMT(0.1/12, 1, 24, $2000)", -75.62),
    ] {
        let result = eval(formula).unwrap_or_else(|e| panic!("{formula}: {e}"));
        assert_eq!(result.unit, dollars(), "{formula}");
        assert_close(result.as_number().unwrap(), expected, 0.005, formula);
    }
}

#[test]
fn money_arguments_are_converted_to_the_first_ones_unit() {
    // 1 EUR is 1.08 USD in the built-in library.
    let result = eval("=FV(0, 1, -100USD, -100EUR)").unwrap();
    assert_eq!(result.unit.canonical(), "USD");
    assert_close(result.as_number().unwrap(), 208.0, 1e-9, "FV in USD");

    for formula in [
        "=NPER(0.12/12, -$100, -$1000, $10000, 1)",
        "=RATE(48, -$200, $8000)",
    ] {
        let with_units = eval(formula).unwrap();
        assert!(with_units.unit.is_dimensionless(), "{formula}");
        assert_close(
            with_units.as_number().unwrap(),
            number(&formula.replace('$', "")),
            1e-12,
            formula,
        );
    }
}

#[test]
fn rates_and_period_counts_reject_units() {
    for formula in [
        "=PMT(5m, 10, 1000)",
        "=PMT($5, 10, 1000)",
        "=PMT(0.01, 10m, 1000)",
        "=PMT(0.01, 10, 1000, 0, 1m)",
        "=PV(0.01, 10year, 100)",
        "=FV(1kg, 10, 100)",
        "=NPV(5m, 100)",
        "=IRR(A1:A2, 1m)",
        "=NPER(1m, -100, 1000)",
        "=RATE(48m, -200, 8000)",
        "=RATE(48, -200, 8000, 0, 0, 1m)",
        "=IPMT(0.01, 1m, 10, 1000)",
        "=PPMT(0.01, 1, 10m, 1000)",
        "=PMT(\"x\", 10, 1000)",
        "=PMT(0.01, 10, \"x\")",
        "=SLN(\"x\", 1, 2)",
    ] {
        let context = column(&[-100.0, 120.0], &Unit::dimensionless());
        assert!(
            matches!(
                eval_with(&context, formula),
                Err(EvalError::InvalidOperation(_))
            ),
            "{formula}: got {:?}",
            eval_with(&context, formula)
        );
    }
}

#[test]
fn a_percentage_is_a_rate() {
    let percent = eval("=PMT(5%, 10, 1000)").unwrap();
    assert!(percent.unit.is_dimensionless());
    assert_eq!(percent.as_number(), Some(number("=PMT(0.05, 10, 1000)")));
    assert_cents("=PMT(5%, 10, 1000)", -129.50);
    assert_close(
        number("=NPER(1%, -100, -1000, 10000, 1)"),
        59.6738657,
        1e-6,
        "NPER with a percentage",
    );
}

#[test]
fn blank_optional_cells_count_as_omitted() {
    let context = MapContext(HashMap::from([(CellAddr::new("A", 1), CellContent::Empty)]));
    let result = eval_with(&context, "=PMT(0.08/12, 10, $10000, A1, A1)").unwrap();
    assert_eq!(result.unit, dollars());
    assert_close(result.as_number().unwrap(), -1037.03, 0.005, "blank fv");
}

#[test]
fn sln_divides_cost_by_life() {
    assert_cents("=SLN(30000, 7500, 10)", 2250.0);

    let bare_life = eval("=SLN($30000, $7500, 10)").unwrap();
    assert_eq!(bare_life.unit, dollars());
    assert_eq!(bare_life.as_number(), Some(2250.0));

    let per_year = eval("=SLN($30000, $7500, 10year)").unwrap();
    assert_eq!(per_year.as_number(), Some(2250.0));
    assert_eq!(per_year.unit, eval("=$1 / 1year").unwrap().unit);
    // Ten years of depreciation give back the depreciable amount.
    let total = eval("=SLN($30000, $7500, 10year) * 10year").unwrap();
    assert_eq!(total.unit.canonical(), dollars().canonical());
    assert_close(total.as_number().unwrap(), 22500.0, 1e-6, "ten years");

    assert!(matches!(
        eval("=SLN(30000, 7500, 0)"),
        Err(EvalError::DivisionByZero)
    ));
}

#[test]
fn argument_counts_are_checked() {
    for formula in [
        "=PMT(0.01, 10)",
        "=PMT(0.01, 10, 1000, 0, 0, 0)",
        "=NPV(0.1)",
        "=IRR()",
        "=RATE(48, -200)",
        "=IPMT(0.01, 1, 10)",
        "=SLN(1, 2)",
    ] {
        assert_num_error(formula);
    }
}
