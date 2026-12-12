//! Display conversion (`core::conversion`) and formula arithmetic
//! (`Arithmetic`, behind `+` and `CONVERT`) must give the same number for
//! the same pair of units, or a cell would show one value and a formula
//! over it would compute with another.
//!
//! Both now convert through one service (`core::units::Converter`, tested
//! directly in `conversion_service.rs`); these tests guard that every caller
//! is wired to it: display (with the workbook's default rates), `+`,
//! `CONVERT` and a cell's displayed value all agree.

use unicel_lib::core::conversion::{convert_value, convert_value_for_display, display_value};
use unicel_lib::core::formula::{parse_formula, Arithmetic, EvalResult, Evaluator};
use unicel_lib::core::settings::UnitPreferences;
use unicel_lib::core::units::{parse_unit, UnitLibrary};
use unicel_lib::core::workbook::DisplayPreference;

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

/// Every caller's wiring gives the same number: display at the workbook's
/// default rates, `+` (which aligns the right operand to the left's unit)
/// and `CONVERT`.
#[test]
fn display_addition_and_convert_agree() {
    let library = UnitLibrary::new();
    let preferences = UnitPreferences::default();
    let arithmetic = Arithmetic::new(&library);
    let evaluator = Evaluator::new(&library);
    let mut disagreements = Vec::new();

    for (from, to) in PAIRS {
        for (from, to) in [(*from, *to), (*to, *from)] {
            let from_unit = parse_unit(from, &library).unwrap();
            let to_unit = parse_unit(to, &library).unwrap();
            let displayed = convert_value_for_display(2.5, from, to, &preferences, &library);
            // 0 in `to` plus 2.5 in `from` is 2.5 `from` expressed in `to`.
            let added = arithmetic
                .add(
                    &EvalResult::new(0.0, to_unit.clone()),
                    &EvalResult::new(2.5, from_unit.clone()),
                )
                .ok()
                .filter(|sum| sum.unit == to_unit && sum.warning.is_none())
                .and_then(|sum| sum.as_number());
            // A unit literal cannot start with `1/` (`2.51/ft^2` reads as
            // 2.51 per square foot), so those pairs are checked without it.
            let converted = if from.starts_with("1/") || to.starts_with("1/") {
                added
            } else {
                parse_formula(&format!("=CONVERT(2.5{from}, 1{to})"))
                    .ok()
                    .and_then(|expr| evaluator.eval(&expr).ok())
                    .and_then(|result| result.as_number())
            };
            match (displayed, added, converted) {
                (Some(d), Some(a), Some(c)) if close(d, a) && close(a, c) => {}
                other => disagreements.push(format!("{from} -> {to}: {other:?}")),
            }
        }
    }

    assert!(
        disagreements.is_empty(),
        "display, + and CONVERT differ:\n{}",
        disagreements.join("\n")
    );
}

/// What a cell shows under Metric and Imperial is what a formula computes
/// when it converts the stored value to the shown unit.
#[test]
fn a_cells_displayed_value_is_the_formula_conversion() {
    let library = UnitLibrary::new();
    let preferences = UnitPreferences::default();
    let arithmetic = Arithmetic::new(&library);
    let mut disagreements = Vec::new();

    let storage_units = PAIRS.iter().flat_map(|(a, b)| [*a, *b]);
    for storage in storage_units {
        for mode in [DisplayPreference::Metric, DisplayPreference::Imperial] {
            let Some(shown) = display_value(1234.5, storage, mode, &preferences, &library) else {
                continue;
            };
            let computed = parse_unit(&shown.unit, &library).ok().and_then(|unit| {
                arithmetic
                    .align(
                        &EvalResult::new(1234.5, parse_unit(storage, &library).unwrap()),
                        &unit,
                        "test",
                    )
                    .ok()
            });
            match computed {
                Some(c) if close(shown.value, c) => {}
                other => disagreements.push(format!(
                    "{storage} shown as {} {} ({mode:?}), computed {other:?}",
                    shown.value, shown.unit
                )),
            }
        }
    }

    assert!(disagreements.is_empty(), "{}", disagreements.join("\n"));
}
