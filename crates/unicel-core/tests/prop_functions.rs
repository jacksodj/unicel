//! Totality of the function library: every registered function, called with
//! random arguments of every kind (numbers, numbers with units, text,
//! booleans typed, computed by comparisons and held in cells, references to
//! blank, text, boolean and error cells, ranges over mixed content), returns
//! `Ok` or `Err` and never panics; a successful result is a well-formed
//! value (a boolean has no unit); a call with a wrong number of arguments is
//! always an `Err`.
//!
//! The list of functions is read from the registry at run time, so new
//! functions are covered without editing this file.

mod prop_support;

use prop_support::*;
use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestRunner};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use unicel_lib::core::formula::{
    Arity, CellContent, EvalContext, EvalError, EvalResult, Evaluator, Expr, FunctionRegistry,
    FunctionSpec,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::Unit;

/// A prepared grid A1:E5 with mixed content: numbers with and without
/// units, text (including numeric-looking text), booleans (E1, E2, E4), a
/// blank, an error and missing cells (D5, E3, E5).
struct MapContext(HashMap<CellAddr, CellContent>);

fn context() -> MapContext {
    let n = |x: f64, symbol: &str| {
        CellContent::Number(
            x,
            if symbol.is_empty() {
                Unit::dimensionless()
            } else {
                unit(symbol)
            },
        )
    };
    let t = |s: &str| CellContent::Text(s.to_string());
    let cells = [
        ("A1", n(3.0, "m")),
        ("A2", n(250.0, "cm")),
        ("A3", n(-2.5, "ft")),
        ("A4", n(0.0, "m")),
        ("A5", n(12.0, "km")),
        ("B1", n(4.0, "")),
        ("B2", n(0.0, "")),
        ("B3", n(-7.25, "")),
        ("B4", n(1.0, "")),
        ("B5", n(45000.0, "")),
        ("C1", t("note")),
        ("C2", CellContent::Empty),
        ("C3", CellContent::Error("Division by zero".to_string())),
        ("C4", t("42")),
        ("C5", t("")),
        ("D1", n(5.0, "s")),
        ("D2", n(2.0, "USD")),
        ("D3", n(1.0, "")),
        ("D4", t("TRUE")),
        ("E1", CellContent::Boolean(true)),
        ("E2", CellContent::Boolean(false)),
        ("E4", CellContent::Boolean(true)),
    ];
    MapContext(
        cells
            .into_iter()
            .map(|(a, c)| (CellAddr::parse(a).unwrap(), c))
            .collect(),
    )
}

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }
}

fn cell_in_grid() -> impl Strategy<Value = Expr> {
    (
        proptest::sample::select(vec!["A", "B", "C", "D", "E"]),
        1usize..=5,
    )
        .prop_map(|(c, r)| Expr::cell_ref(c, r))
}

fn scalar_number() -> impl Strategy<Value = f64> {
    prop_oneof![
        (-10i32..=10).prop_map(f64::from),
        -1e6..1e6f64,
        -2.0..2.0f64,
        Just(0.0),
        Just(1.0),
        Just(0.5),
    ]
}

fn argument() -> impl Strategy<Value = Expr> {
    let unit_symbols: Vec<&str> = POOL.iter().map(|(s, _)| *s).collect();
    let leaf = prop_oneof![
        4 => scalar_number().prop_map(Expr::number),
        2 => (scalar_number(), proptest::sample::select(unit_symbols))
            .prop_map(|(x, u)| Expr::number_with_unit(x, u)),
        2 => prop_oneof![
            Just(String::new()),
            Just("abc".to_string()),
            Just("42".to_string()),
            Just("TRUE".to_string()),
            Just("2024-01-31".to_string()),
            Just("m".to_string()),
            Just("a\"b".to_string()),
            "\\PC{0,8}",
        ]
        .prop_map(Expr::string),
        1 => any::<bool>().prop_map(Expr::boolean),
        3 => cell_in_grid(),
        2 => (cell_in_grid(), cell_in_grid()).prop_map(|(a, b)| Expr::range(a, b)),
        1 => Just(Expr::cell_ref("Z", 99)),
    ];
    leaf.prop_recursive(2, 6, 2, |inner| {
        prop_oneof![
            (inner.clone(), inner.clone()).prop_map(|(a, b)| Expr::new_divide(a, b)),
            (inner.clone(), inner.clone()).prop_map(|(a, b)| Expr::new_add(a, b)),
            // Comparisons and NOT produce booleans from any operands.
            (inner.clone(), inner.clone()).prop_map(|(a, b)| Expr::greater_than(a, b)),
            (inner.clone(), inner.clone()).prop_map(|(a, b)| Expr::equal(a, b)),
            inner.prop_map(Expr::new_not),
        ]
    })
}

/// Argument counts to try: every accepted count near the bounds, and one
/// either side of them.
fn counts(arity: Arity) -> Vec<usize> {
    let mut counts: Vec<usize> = match arity {
        Arity::Exact(n) => vec![n.saturating_sub(1), n, n + 1],
        Arity::Between(min, max) => (min.saturating_sub(1)..=max + 1).collect(),
        Arity::AtLeast(min) => (min.saturating_sub(1)..=min + 3).collect(),
        Arity::Any => (0..=4).collect(),
    };
    counts.dedup();
    counts
}

fn call(name: &str, args: Vec<Expr>) -> std::thread::Result<Result<EvalResult, EvalError>> {
    let context = context();
    let expr = Expr::function(name, args);
    catch_unwind(AssertUnwindSafe(|| {
        Evaluator::with_context(library(), &context).eval(&expr)
    }))
}

fn check_function(spec: &FunctionSpec, cases: u32) -> Result<(), String> {
    let mut runner = TestRunner::new(prop_support::cases(cases));
    let strategy = proptest::sample::select(counts(spec.arity))
        .prop_flat_map(|n| proptest::collection::vec(argument(), n));
    let names: Vec<&str> = std::iter::once(spec.name)
        .chain(spec.aliases.iter().copied())
        .collect();
    runner
        .run(
            &(strategy, proptest::sample::select(names)),
            |(args, name)| {
                let shown = format!("{}", Expr::function(name, args.clone()));
                let count = args.len();
                match call(name, args) {
                    Err(_) => Err(TestCaseError::fail(format!("={} panicked", shown))),
                    Ok(Ok(value)) if !spec.arity.accepts(count) => Err(TestCaseError::fail(
                        format!("={} has the wrong arity but returned {:?}", shown, value),
                    )),
                    Ok(Ok(value)) if value.is_boolean() && !value.unit.is_dimensionless() => {
                        Err(TestCaseError::fail(format!(
                            "={} returned a boolean with a unit: {:?}",
                            shown, value
                        )))
                    }
                    Ok(_) => Ok(()),
                }
            },
        )
        .map_err(|e| format!("{}: {}", spec.name, e))
}

/// Every registered function is total over random arguments.
#[test]
fn every_function_is_total() {
    // Silence the default hook so expected panics (which we catch and
    // report) do not flood the output; restore it afterwards.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let failures: Vec<String> = FunctionRegistry::standard()
        .specs()
        .into_iter()
        .filter_map(|spec| check_function(spec, 48).err())
        .collect();
    std::panic::set_hook(hook);
    assert!(
        failures.is_empty(),
        "{} function(s) failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The registry is not empty and every spec describes itself.
#[test]
fn every_spec_is_well_formed() {
    let registry = FunctionRegistry::standard();
    assert!(!registry.is_empty());
    for spec in registry.specs() {
        assert!(
            spec.signature.starts_with(spec.name),
            "{}: signature {:?}",
            spec.name,
            spec.signature
        );
        assert!(registry.contains(spec.name));
        for alias in spec.aliases {
            assert!(registry.contains(alias), "{} alias {}", spec.name, alias);
        }
        if let Arity::Between(min, max) = spec.arity {
            assert!(min <= max, "{}: arity {:?}", spec.name, spec.arity);
        }
    }
}
