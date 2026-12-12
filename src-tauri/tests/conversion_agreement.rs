//! Display conversion (`core::conversion`) and formula arithmetic
//! (`Arithmetic`, behind `+` and `CONVERT`) are separate code paths. They
//! must give the same number for the same pair of units, or a cell would
//! show one value and a formula over it would compute with another.

use unicel_lib::core::conversion::convert_value;
use unicel_lib::core::formula::{Arithmetic, EvalResult};
use unicel_lib::core::units::{parse_unit, UnitLibrary};

/// Pairs of units of one dimension, simple and compound, including the
/// rate periods (`/month`, `/quarter`, `/year`) both paths treat specially.
const PAIRS: &[(&str, &str)] = &[
    ("m", "ft"),
    ("km", "mi"),
    ("kg", "lb"),
    ("hr", "s"),
    ("day", "hr"),
    ("month", "day"),
    ("year", "month"),
    ("quarter", "month"),
    ("GB", "MB"),
    ("USD", "EUR"),
    ("GBP", "EUR"),
    ("mi/hr", "km/hr"),
    ("mi/hr", "m/s"),
    ("ft^2", "m^2"),
    ("m^3", "ft^3"),
    ("1/ft^2", "1/m^2"),
    ("USD/hr", "USD/month"),
    ("USD/month", "USD/year"),
    ("USD/quarter", "USD/year"),
    ("USD/day", "USD/hr"),
    ("EUR/hr", "USD/month"),
    ("USD/GB", "USD/MB"),
    ("USD/GB/month", "USD/GB/hr"),
    ("kg*m/s^2", "lb*ft/s^2"),
    ("GB/hr", "MB/s"),
];

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-300)
}

#[test]
fn display_conversion_and_formula_arithmetic_agree() {
    let library = UnitLibrary::new();
    let arithmetic = Arithmetic::new(&library);
    let mut disagreements = Vec::new();

    for (from, to) in PAIRS {
        for (from, to) in [(*from, *to), (*to, *from)] {
            let from_unit = parse_unit(from, &library).unwrap_or_else(|e| panic!("{from}: {e}"));
            let to_unit = parse_unit(to, &library).unwrap_or_else(|e| panic!("{to}: {e}"));
            for value in [1.0, 2.5, 1234.5] {
                let displayed = convert_value(value, from, to, &library);
                let computed = arithmetic
                    .align(&EvalResult::new(value, from_unit.clone()), &to_unit, "test")
                    .ok();
                match (displayed, computed) {
                    (Some(d), Some(c)) if close(d, c) => {}
                    other => disagreements.push(format!("{value} {from} -> {to}: {other:?}")),
                }
            }
        }
    }

    assert!(
        disagreements.is_empty(),
        "display (left) and formula (right) conversions differ:\n{}",
        disagreements.join("\n")
    );
}

/// Where the library gives a factor in both directions, each must be the
/// exact inverse of the other, or converting there and back drifts and the
/// answer depends on which direction a calculation happened to use.
#[test]
fn every_two_way_conversion_is_an_exact_inverse() {
    let library = UnitLibrary::new();
    let symbols: Vec<&str> = library.symbols().collect();
    let mut drifting = Vec::new();
    for a in &symbols {
        for b in &symbols {
            if a >= b {
                continue;
            }
            let (Some(forward), Some(back)) =
                (library.get_conversion(a, b), library.get_conversion(b, a))
            else {
                continue;
            };
            // Offset conversions (temperature) are checked by a round trip.
            let there_and_back = back.convert(forward.convert(1.0));
            if (there_and_back - 1.0).abs() > 1e-12 {
                drifting.push(format!("{a} <-> {b}: 1 becomes {there_and_back}"));
            }
        }
    }
    assert!(drifting.is_empty(), "{}", drifting.join("\n"));
}
