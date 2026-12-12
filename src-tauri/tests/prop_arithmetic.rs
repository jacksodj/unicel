//! Laws of `Arithmetic` over random `(number, unit)` values, and the
//! fail-soft rule for mismatched dimensions (decision D19) end to end
//! through the `Evaluator`.

mod prop_support;

use prop_support::*;
use proptest::prelude::*;
use std::cmp::Ordering;
use unicel_lib::core::formula::{Arithmetic, EvalError, EvalResult, Evaluator, Expr};
use unicel_lib::core::units::Unit;

fn arithmetic() -> Arithmetic<'static> {
    Arithmetic::new(library())
}

fn value(index: usize, number: f64) -> EvalResult {
    EvalResult::new(number, unit(POOL[index].0))
}

/// `x` expressed in `target`'s unit (panics if the units do not align).
fn in_unit_of(x: &EvalResult, target: &EvalResult) -> f64 {
    arithmetic()
        .align(x, &target.unit, "test")
        .unwrap_or_else(|e| panic!("{:?} does not align to {:?}: {}", x, target.unit, e))
}

/// A value that is a plain number or a number in a pool unit.
fn quantity() -> impl Strategy<Value = EvalResult> {
    prop_oneof![
        3 => (pool_index(), magnitude()).prop_map(|(u, x)| value(u, x)),
        1 => magnitude().prop_map(EvalResult::scalar),
    ]
}

/// Two values whose units have different dimensions (a unit and a plain
/// number count as different).
fn mismatched_pair() -> impl Strategy<Value = (EvalResult, EvalResult)> {
    (quantity(), quantity()).prop_filter("different dimensions", |(a, b)| {
        a.unit.dimension().exponents() != b.unit.dimension().exponents()
    })
}

fn compatible_values() -> impl Strategy<Value = (EvalResult, EvalResult)> {
    (compatible_pair(), magnitude(), magnitude())
        .prop_map(|((a, b), x, y)| (value(a, x), value(b, y)))
}

/// A formula tree over unit literals, with the oracle's verdict: the
/// dimension exponents of its value and whether an addition or subtraction
/// somewhere mixed dimensions.
#[derive(Debug, Clone)]
struct Formula {
    expr: Expr,
    exponents: Exponents,
    mismatch: bool,
}

fn literal() -> impl Strategy<Value = Formula> {
    prop_oneof![
        3 => (pool_index(), 1u32..1000).prop_map(|(u, n)| Formula {
            expr: Expr::number_with_unit(f64::from(n), POOL[u].0),
            exponents: exponents_of(&POOL[u].1),
            mismatch: false,
        }),
        1 => (1u32..1000).prop_map(|n| Formula {
            expr: Expr::number(f64::from(n)),
            exponents: Exponents::new(),
            mismatch: false,
        }),
    ]
}

fn formula() -> impl Strategy<Value = Formula> {
    literal().prop_recursive(4, 24, 2, |inner| {
        (inner.clone(), inner, 0..4u8).prop_map(|(l, r, op)| {
            let mismatch = l.mismatch || r.mismatch;
            match op {
                0 | 1 => {
                    let same = l.exponents == r.exponents;
                    Formula {
                        expr: if op == 0 {
                            Expr::new_add(l.expr, r.expr)
                        } else {
                            Expr::new_subtract(l.expr, r.expr)
                        },
                        exponents: if same { l.exponents } else { Exponents::new() },
                        mismatch: mismatch || !same,
                    }
                }
                2 => {
                    let mut exponents = l.exponents;
                    combine(&mut exponents, &r.exponents, 1);
                    Formula {
                        expr: Expr::new_multiply(l.expr, r.expr),
                        exponents,
                        mismatch,
                    }
                }
                _ => {
                    let mut exponents = l.exponents;
                    combine(&mut exponents, &r.exponents, -1);
                    Formula {
                        expr: Expr::new_divide(l.expr, r.expr),
                        exponents,
                        mismatch,
                    }
                }
            }
        })
    })
}

proptest! {
    #![proptest_config(cases(256))]

    /// Compatible addition: the result is in the left operand's unit (D1),
    /// equals `l + r` with `r` converted, and carries no warning.
    #[test]
    fn compatible_addition_takes_the_left_unit((a, b) in compatible_values()) {
        let sum = arithmetic().add(&a, &b).unwrap();
        prop_assert_eq!(&sum.unit, &a.unit);
        prop_assert!(sum.warning.is_none());
        let expected = a.as_number().unwrap() + in_unit_of(&b, &a);
        prop_assert_eq!(sum.as_number().unwrap(), expected);

        let difference = arithmetic().subtract(&a, &b).unwrap();
        prop_assert_eq!(&difference.unit, &a.unit);
        prop_assert!(difference.warning.is_none());
        prop_assert_eq!(difference.as_number().unwrap(), a.as_number().unwrap() - in_unit_of(&b, &a));
    }

    /// `a + b`, expressed in b's unit, equals `b + a`.
    #[test]
    fn addition_commutes_up_to_conversion((a, b) in compatible_values()) {
        let ab = arithmetic().add(&a, &b).unwrap();
        let ba = arithmetic().add(&b, &a).unwrap();
        let scale = a.as_number().unwrap().abs() + in_unit_of(&b, &a).abs();
        let scale_in_b = in_unit_of(&EvalResult::new(scale, a.unit.clone()), &b);
        prop_assert!(
            close_to_scale(in_unit_of(&ab, &b), ba.as_number().unwrap(), CONVERSION_TOLERANCE, scale_in_b),
            "{:?} + {:?}: {:?} vs {:?}", a, b, ab, ba
        );
    }

    /// `a - a = 0` and `(a + b) - b = a`.
    #[test]
    fn subtraction_undoes_addition((a, b) in compatible_values()) {
        let zero = arithmetic().subtract(&a, &a).unwrap();
        prop_assert_eq!(zero.as_number(), Some(0.0));
        prop_assert_eq!(&zero.unit, &a.unit);

        let back = arithmetic()
            .subtract(&arithmetic().add(&a, &b).unwrap(), &b)
            .unwrap();
        prop_assert_eq!(&back.unit, &a.unit);
        let scale = a.as_number().unwrap().abs() + in_unit_of(&b, &a).abs();
        prop_assert!(
            close_to_scale(back.as_number().unwrap(), a.as_number().unwrap(), 1e-9, scale),
            "({:?} + {:?}) - b = {:?}", a, b, back
        );
    }

    /// `(a + b) + c = a + (b + c)` within tolerance.
    #[test]
    fn addition_associates(
        group in proptest::sample::select(pool_groups()),
        picks in proptest::collection::vec((any::<proptest::sample::Index>(), magnitude()), 3),
    ) {
        let [a, b, c] = [0, 1, 2].map(|i| value(picks[i].0.get(&group).to_owned(), picks[i].1));
        let left = arithmetic().add(&arithmetic().add(&a, &b).unwrap(), &c).unwrap();
        let right = arithmetic().add(&a, &arithmetic().add(&b, &c).unwrap()).unwrap();
        prop_assert_eq!(&left.unit, &right.unit);
        let scale: f64 = [&a, &b, &c].iter().map(|v| in_unit_of(v, &a).abs()).sum();
        prop_assert!(
            close_to_scale(left.as_number().unwrap(), right.as_number().unwrap(), CONVERSION_TOLERANCE, scale),
            "{:?} vs {:?}", left, right
        );
    }

    /// D19: adding or subtracting different dimensions never errors; it
    /// computes on the raw numbers, is dimensionless and warns.
    #[test]
    fn mismatched_addition_fails_soft((a, b) in mismatched_pair()) {
        let (l, r) = (a.as_number().unwrap(), b.as_number().unwrap());
        let sum = arithmetic().add(&a, &b);
        prop_assert!(sum.is_ok(), "{:?} + {:?} errored: {:?}", a, b, sum);
        let sum = sum.unwrap();
        prop_assert_eq!(sum.as_number(), Some(l + r));
        prop_assert!(sum.unit.is_dimensionless());
        prop_assert!(sum.warning.is_some());

        let difference = arithmetic().subtract(&a, &b).unwrap();
        prop_assert_eq!(difference.as_number(), Some(l - r));
        prop_assert!(difference.unit.is_dimensionless());
        prop_assert!(difference.warning.is_some());
    }

    /// Plain numbers add without a warning.
    #[test]
    fn plain_numbers_add_without_warning(x in magnitude(), y in magnitude()) {
        let sum = arithmetic().add(&EvalResult::scalar(x), &EvalResult::scalar(y)).unwrap();
        prop_assert_eq!(sum.as_number(), Some(x + y));
        prop_assert!(sum.warning.is_none());
    }

    /// Through the evaluator, a formula warns exactly when an addition or
    /// subtraction somewhere in it mixes dimensions, and its result has the
    /// dimension the oracle predicts.
    #[test]
    fn evaluator_warns_exactly_on_mismatches(f in formula()) {
        let evaluator = Evaluator::new(library());
        let result = evaluator.eval(&f.expr);
        // A subtraction can come to exactly zero and then be divided by:
        // that is a correct #DIV/0!, and says nothing about warnings.
        prop_assume!(!matches!(result, Err(EvalError::DivisionByZero)));
        prop_assert!(result.is_ok(), "={} failed: {:?}", f.expr, result);
        let result = result.unwrap();
        prop_assert_eq!(
            result.warning.is_some(), f.mismatch,
            "={} gave {:?}", f.expr, result
        );
        prop_assert_eq!(
            result.unit.dimension().exponents(), f.exponents.clone(),
            "={} gave unit {:?}", f.expr, result.unit
        );
        if f.exponents.is_empty() {
            prop_assert!(result.unit.is_dimensionless(), "={} gave unit {:?}", f.expr, result.unit);
        }
    }

    /// `align_all` over a set with mixed dimensions returns the raw numbers
    /// and the dimensionless unit.
    #[test]
    fn align_all_fails_soft_on_mixed_sets(
        values in proptest::collection::vec(quantity(), 2..8),
    ) {
        let first = values[0].unit.dimension().exponents();
        let mixed = values.iter().any(|v| v.unit.dimension().exponents() != first);
        let (numbers, unit) = arithmetic().align_all(&values, "SUM").unwrap();
        prop_assert_eq!(numbers.len(), values.len());
        if mixed {
            prop_assert!(unit.is_dimensionless());
            let raw: Vec<f64> = values.iter().map(|v| v.as_number().unwrap()).collect();
            prop_assert_eq!(numbers, raw);
        } else {
            prop_assert_eq!(&unit, &values[0].unit);
            for (number, v) in numbers.iter().zip(&values) {
                prop_assert_eq!(*number, in_unit_of(v, &values[0]));
            }
        }
    }

    /// Multiplication commutes in value and dimension.
    #[test]
    fn multiplication_commutes(a in quantity(), b in quantity()) {
        let ab = arithmetic().multiply(&a, &b).unwrap();
        let ba = arithmetic().multiply(&b, &a).unwrap();
        prop_assert_eq!(ab.unit.dimension().exponents(), ba.unit.dimension().exponents());
        prop_assert!(
            close(si_value(&ab).unwrap(), si_value(&ba).unwrap(), 1e-9),
            "{:?} * {:?}: {:?} vs {:?}", a, b, ab, ba
        );
    }

    /// `a * b / b = a`, in a's dimension and value.
    #[test]
    fn division_undoes_multiplication(a in quantity(), b in quantity()) {
        prop_assume!(b.as_number().unwrap() != 0.0);
        let product = arithmetic().multiply(&a, &b).unwrap();
        let back = arithmetic().divide(&product, &b).unwrap();
        prop_assert_eq!(back.unit.dimension().exponents(), a.unit.dimension().exponents());
        prop_assert!(
            close(in_unit_of(&back, &a), a.as_number().unwrap(), 1e-9),
            "{:?} * {:?} / b = {:?}", a, b, back
        );
    }

    /// A dimensionless factor keeps the unit exactly.
    #[test]
    fn scalar_multiplication_keeps_the_unit(a in quantity(), k in magnitude()) {
        let scaled = arithmetic().multiply(&a, &EvalResult::scalar(k)).unwrap();
        prop_assert_eq!(&scaled.unit, &a.unit);
        prop_assert_eq!(scaled.as_number(), Some(a.as_number().unwrap() * k));
        let scaled = arithmetic().multiply(&EvalResult::scalar(k), &a).unwrap();
        prop_assert_eq!(&scaled.unit, &a.unit);
    }

    /// Division by any zero is `DivisionByZero`, never inf or a panic.
    #[test]
    fn division_by_zero_is_an_error(a in quantity(), zero_unit in proptest::option::of(pool_index())) {
        let zero = match zero_unit {
            Some(u) => value(u, 0.0),
            None => EvalResult::scalar(0.0),
        };
        prop_assert!(matches!(arithmetic().divide(&a, &zero), Err(EvalError::DivisionByZero)));
    }

    /// `compare` is antisymmetric across units of one dimension.
    #[test]
    fn comparison_is_antisymmetric((a, b) in compatible_values()) {
        let (x, y) = (a.as_number().unwrap(), in_unit_of(&b, &a));
        // Values equal to within conversion error may legitimately order
        // differently depending on which side is converted.
        prop_assume!(!close(x, y, 1e-4));
        let ab = arithmetic().compare(&a, &b).unwrap();
        let ba = arithmetic().compare(&b, &a).unwrap();
        prop_assert_eq!(ab, ba.map(Ordering::reverse));
        prop_assert_eq!(ab, x.partial_cmp(&y));
    }

    /// `1 km` against `x m` agrees with `1000` against `x`.
    #[test]
    fn comparison_converts(x in 0.0..2000.0f64) {
        prop_assume!((x - 1000.0).abs() > 1e-6);
        let km = EvalResult::new(1.0, unit("km"));
        let metres = EvalResult::new(x, unit("m"));
        prop_assert_eq!(arithmetic().compare(&km, &metres).unwrap(), 1000.0f64.partial_cmp(&x));
        prop_assert_eq!(arithmetic().compare(&metres, &km).unwrap(), x.partial_cmp(&1000.0));
    }

    /// Comparing different dimensions is an error, not a panic or an order.
    #[test]
    fn comparison_across_dimensions_errors((a, b) in incompatible_pair(), x in magnitude(), y in magnitude()) {
        let result = arithmetic().compare(&value(a, x), &value(b, y));
        prop_assert!(matches!(result, Err(EvalError::IncompatibleUnits { .. })), "{:?}", result);
    }
}

/// The dimensionless unit the fail-soft rule produces is the plain one.
#[test]
fn fail_soft_result_is_plainly_dimensionless() {
    let sum = arithmetic()
        .add(
            &EvalResult::new(5.0, unit("m")),
            &EvalResult::new(10.0, unit("s")),
        )
        .unwrap();
    assert_eq!(sum.unit, Unit::dimensionless());
    assert_eq!(sum.as_number(), Some(15.0));
}

/// Regression (fixed): compound units of one dimension written with
/// different symbols did not align, so `1 B*m + 1 B*cm` fell back to the
/// fail-soft path and warned "incompatible units". `align` now converts
/// symbol by symbol as a last resort.
#[test]
fn regression_compound_units_of_one_dimension_align() {
    let evaluator = Evaluator::new(library());
    let expr = Expr::new_add(
        Expr::new_multiply(
            Expr::number_with_unit(1.0, "B"),
            Expr::number_with_unit(1.0, "m"),
        ),
        Expr::new_multiply(
            Expr::number_with_unit(1.0, "B"),
            Expr::number_with_unit(1.0, "cm"),
        ),
    );
    let sum = evaluator.eval(&expr).unwrap();
    assert!(sum.warning.is_none(), "{:?}", sum.warning);
    assert!(close(sum.as_number().unwrap(), 1.01, 1e-12));
    assert_eq!(sum.unit.canonical(), "B*m");

    let feet_metres = Expr::new_multiply(
        Expr::number_with_unit(1.0, "ft"),
        Expr::number_with_unit(1.0, "m"),
    );
    let square_metres = Expr::new_multiply(
        Expr::number_with_unit(1.0, "m"),
        Expr::number_with_unit(1.0, "m"),
    );
    let sum = evaluator
        .eval(&Expr::new_add(square_metres, feet_metres))
        .unwrap();
    assert!(sum.warning.is_none());
    assert!(close(sum.as_number().unwrap(), 1.3048, 1e-12));
}

/// Found by `evaluator_warns_exactly_on_mismatches` in CI: a fail-soft
/// subtraction that comes to zero is still a zero to divide by.
#[test]
fn regression_dividing_by_a_fail_soft_zero_is_a_division_by_zero() {
    let evaluator = Evaluator::new(library());
    let expr = unicel_lib::core::formula::parse_formula("=1m / (1m * (70m - 70s))").unwrap();
    assert!(matches!(
        evaluator.eval(&expr),
        Err(EvalError::DivisionByZero)
    ));
}
