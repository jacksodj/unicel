//! Property-based checks of the unit algebra and the conversion table.
//!
//! Oracles: dimension exponents computed independently of the engine (a
//! `BTreeMap` the test adds and subtracts itself), and the value of every
//! result expressed in base units (`m`, `kg`, `s`, `USD`, `B`).

mod prop_support;

use prop_support::*;
use proptest::prelude::*;
use unicel_lib::core::formula::{Arithmetic, EvalResult};
use unicel_lib::core::units::Unit;

#[derive(Debug, Clone)]
enum Step {
    Multiply(usize, f64),
    Divide(usize, f64),
    Power(i32),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (pool_index(), positive()).prop_map(|(u, v)| Step::Multiply(u, v)),
        3 => (pool_index(), positive()).prop_map(|(u, v)| Step::Divide(u, v)),
        1 => (-3i32..=3).prop_map(Step::Power),
    ]
}

fn all_conversion_units() -> Vec<&'static str> {
    POOL.iter()
        .map(|(symbol, _)| *symbol)
        .chain(TEMPERATURES.iter().copied())
        .collect()
}

/// Units grouped by dimension, temperature included.
fn conversion_groups() -> Vec<Vec<&'static str>> {
    let mut groups: Vec<Vec<&'static str>> = pool_groups()
        .into_iter()
        .map(|group| group.into_iter().map(|i| POOL[i].0).collect())
        .collect();
    groups.push(TEMPERATURES.to_vec());
    groups
}

fn compatible_triple() -> impl Strategy<Value = (&'static str, &'static str, &'static str)> {
    let groups = conversion_groups();
    (0..groups.len()).prop_flat_map(move |g| {
        let group = groups[g].clone();
        (
            proptest::sample::select(group.clone()),
            proptest::sample::select(group.clone()),
            proptest::sample::select(group),
        )
    })
}

proptest! {
    #![proptest_config(cases(256))]

    /// `multiply`, `divide` and `power` produce the dimension the exponent
    /// oracle predicts, a cancelled result is dimensionless, and the result
    /// is the same physical quantity (equal in base units).
    #[test]
    fn unit_algebra_matches_the_dimension_oracle(
        first in pool_index(),
        first_value in positive(),
        steps in proptest::collection::vec(step(), 1..6),
    ) {
        let library = library();
        let arithmetic = Arithmetic::new(library);
        let (symbol, dimension) = &POOL[first];
        let mut result = EvalResult::new(first_value, unit(symbol));
        let mut oracle = exponents_of(dimension);
        let mut expected_si = first_value * si_factor(&unit(symbol)).unwrap();

        for step in &steps {
            result = match step {
                Step::Multiply(u, v) => {
                    let (s, d) = &POOL[*u];
                    combine(&mut oracle, &exponents_of(d), 1);
                    expected_si *= v * si_factor(&unit(s)).unwrap();
                    arithmetic.multiply(&result, &EvalResult::new(*v, unit(s))).unwrap()
                }
                Step::Divide(u, v) => {
                    let (s, d) = &POOL[*u];
                    combine(&mut oracle, &exponents_of(d), -1);
                    expected_si /= v * si_factor(&unit(s)).unwrap();
                    arithmetic.divide(&result, &EvalResult::new(*v, unit(s))).unwrap()
                }
                Step::Power(n) => {
                    for power in oracle.values_mut() {
                        *power *= n;
                    }
                    oracle.retain(|_, p| *p != 0);
                    expected_si = expected_si.powi(*n);
                    arithmetic.power(&result, &EvalResult::scalar(f64::from(*n))).unwrap()
                }
            };

            prop_assert_eq!(
                result.unit.dimension().exponents(), oracle.clone(),
                "after {:?}: unit {:?}", step, result.unit
            );
            if oracle.is_empty() {
                prop_assert!(
                    result.unit.is_dimensionless(),
                    "after {:?}: cancelled unit {:?} is not dimensionless", step, result.unit
                );
            }
            let actual_si = si_value(&result);
            prop_assert!(actual_si.is_some(), "after {:?}: unit {:?} has unknown symbols", step, result.unit);
            prop_assert!(
                close(actual_si.unwrap(), expected_si, 1e-4),
                "after {:?}: {:?} is {} in base units, expected {}",
                step, result, actual_si.unwrap(), expected_si
            );
        }
    }

    /// Converting there and back returns the original value, for every
    /// compatible pair (temperature included).
    #[test]
    fn conversion_round_trips((a, b, _) in compatible_triple(), x in magnitude()) {
        let library = library();
        let there = library.convert(x, a, b);
        prop_assert!(there.is_some(), "no conversion {} -> {}", a, b);
        let back = library.convert(there.unwrap(), b, a);
        prop_assert!(back.is_some(), "no conversion {} -> {}", b, a);
        prop_assert!(
            close(back.unwrap(), x, CONVERSION_TOLERANCE),
            "{} {} -> {} {} -> {} {}", x, a, there.unwrap(), b, back.unwrap(), a
        );
    }

    /// Converting directly agrees with converting through any third unit.
    #[test]
    fn conversion_paths_agree((a, b, c) in compatible_triple(), x in magnitude()) {
        let library = library();
        let direct = library.convert(x, a, c).unwrap();
        let via = library
            .convert(library.convert(x, a, b).unwrap(), b, c)
            .unwrap();
        prop_assert!(
            close(direct, via, CONVERSION_TOLERANCE),
            "{} {} -> {}: direct {}, via {} {}", x, a, c, direct, b, via
        );
    }

    /// Conversion preserves order (all factors are positive).
    #[test]
    fn conversion_is_monotonic((a, b, _) in compatible_triple(), x in magnitude(), y in magnitude()) {
        let library = library();
        let (cx, cy) = (library.convert(x, a, b).unwrap(), library.convert(y, a, b).unwrap());
        if x < y {
            prop_assert!(cx <= cy, "{} < {} {} but {} > {} {}", x, y, a, cx, cy, b);
        }
    }

    /// Units of different dimensions never convert.
    #[test]
    fn incompatible_units_do_not_convert(
        a in proptest::sample::select(all_conversion_units()),
        b in proptest::sample::select(all_conversion_units()),
        x in magnitude(),
    ) {
        let library = library();
        let compatible = unit(a).is_compatible(&unit(b));
        prop_assert_eq!(library.convert(x, a, b).is_some(), compatible, "{} -> {}", a, b);
        prop_assert_eq!(library.can_convert(a, b), compatible);
    }

    /// `is_compatible` is an equivalence relation that agrees with equality
    /// of the exponent maps, also for compound units built by the algebra.
    #[test]
    fn compatibility_is_an_equivalence(
        units in proptest::collection::vec((pool_index(), pool_index(), any::<bool>()), 3),
    ) {
        let arithmetic = Arithmetic::new(library());
        let build = |(a, b, divide): (usize, usize, bool)| -> Unit {
            let (left, right) = (EvalResult::new(1.0, unit(POOL[a].0)), EvalResult::new(1.0, unit(POOL[b].0)));
            if divide {
                arithmetic.divide(&left, &right).unwrap().unit
            } else {
                arithmetic.multiply(&left, &right).unwrap().unit
            }
        };
        let mut all: Vec<Unit> = units.iter().map(|&u| build(u)).collect();
        all.extend(units.iter().map(|&(a, _, _)| unit(POOL[a].0)));

        for x in &all {
            prop_assert!(x.is_compatible(x));
            for y in &all {
                prop_assert_eq!(x.is_compatible(y), y.is_compatible(x));
                prop_assert_eq!(
                    x.is_compatible(y),
                    x.dimension().exponents() == y.dimension().exponents()
                );
                for z in &all {
                    if x.is_compatible(y) && y.is_compatible(z) {
                        prop_assert!(x.is_compatible(z), "{} ~ {} ~ {}", x, y, z);
                    }
                }
            }
        }
    }
}

/// Every pair of pool units that `is_compatible` accepts has a conversion.
#[test]
fn compatible_pool_units_are_convertible() {
    let library = library();
    for a in all_conversion_units() {
        for b in all_conversion_units() {
            if unit(a).is_compatible(&unit(b)) {
                assert!(
                    library.convert(1.0, a, b).is_some(),
                    "{a} and {b} are compatible but do not convert"
                );
            }
        }
    }
}

/// Deferred finding (`core/units/parser.rs` also files tokens under
/// `DigitalStorage`, and that file belongs to another change): `Tok` is
/// "compatible" with bytes, yet no conversion exists, so `1 Tok + 1 B`
/// fails soft with an "incompatible units" warning between two compatible
/// units.
#[test]
#[ignore = "tokens share the DigitalStorage dimension with bytes but have no conversion (library.rs + units/parser.rs)"]
fn token_units_are_compatible_with_bytes_but_not_convertible() {
    assert!(unit("Tok").is_compatible(&unit("B")));
    assert!(library().convert(1.0, "Tok", "B").is_some());
}

// Regression tests for defects the properties above found (all fixed).

/// `1 s / 1 min` used to stay `1 s/min`, a compound unit with zero net
/// exponents that is not dimensionless (so `+ 1` then warned), because
/// cancellation used only exact rational conversion ratios.
#[test]
fn regression_cancelling_across_scales_is_dimensionless() {
    let arithmetic = Arithmetic::new(library());
    let ratio = arithmetic
        .divide(
            &EvalResult::new(1.0, unit("s")),
            &EvalResult::new(1.0, unit("min")),
        )
        .unwrap();
    assert!(ratio.unit.is_dimensionless(), "{:?}", ratio.unit);
    assert!(close(ratio.as_number().unwrap(), 1.0 / 60.0, 1e-12));

    let ratio = arithmetic
        .divide(
            &EvalResult::new(1.0, unit("m")),
            &EvalResult::new(1.0, unit("cm")),
        )
        .unwrap();
    assert!(ratio.unit.is_dimensionless());
    assert!(close(ratio.as_number().unwrap(), 100.0, 1e-12));
}

/// `(5 ft)^2` used to be `25 m^2`: the power rebuilt the unit from its
/// dimensions, naming it in the standard unit without converting.
#[test]
fn regression_power_keeps_the_base_symbols() {
    let arithmetic = Arithmetic::new(library());
    let area = arithmetic
        .power(&EvalResult::new(5.0, unit("ft")), &EvalResult::scalar(2.0))
        .unwrap();
    assert_eq!(area.as_number(), Some(25.0));
    assert_eq!(area.unit.canonical(), "ft^2");

    let inverse = arithmetic
        .power(&EvalResult::new(2.0, unit("hr")), &EvalResult::scalar(-1.0))
        .unwrap();
    assert_eq!(inverse.unit.canonical(), "1/hr");
}

/// Month and quarter had two different lengths (30.42 days, and 2,628,000 s
/// = 30.4167 days), and GBP -> EUR disagreed with GBP -> USD -> EUR, so a
/// conversion's answer depended on the path the search took.
#[test]
fn regression_conversion_table_is_consistent() {
    let library = library();
    let via_days = library.convert(1.0, "month", "day").unwrap() * 86_400.0;
    assert!(close(via_days, 2_628_000.0, 1e-12), "{via_days}");
    let quarter_days = library.convert(1.0, "quarter", "day").unwrap();
    assert!(close(quarter_days, 91.25, 1e-12), "{quarter_days}");
    let via_usd = library
        .convert(library.convert(1.0, "GBP", "USD").unwrap(), "USD", "EUR")
        .unwrap();
    assert!(close(
        library.convert(1.0, "GBP", "EUR").unwrap(),
        via_usd,
        1e-12
    ));
}
