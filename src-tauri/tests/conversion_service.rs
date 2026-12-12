//! Direct checks of the conversion service (`core::units::Converter`), the
//! one implementation every caller converts with.
//!
//! Oracle: the value of a unit in base units (`m`, `kg`, `s`, `USD`, `B`),
//! computed by the test symbol by symbol from the library's single-symbol
//! table, and dimension exponents the test adds up itself.

mod prop_support;

use prop_support::*;
use proptest::prelude::*;
use std::collections::BTreeMap;
use unicel_lib::core::units::{
    parse_unit, BaseDimension, ConversionError, Converter, RateSource, Ratio,
};

/// A compound unit: pool symbols with non-zero powers, in written order.
type Terms = Vec<(usize, i32)>;

/// Unit text for `terms` the way a user writes it: numerator terms joined
/// by `*`, then `/` and the denominator terms (`1/...` when there is no
/// numerator).
fn text(terms: &Terms) -> String {
    let term = |(index, power): (usize, i32)| {
        let symbol = POOL[index].0;
        if power == 1 {
            symbol.to_string()
        } else {
            format!("{symbol}^{power}")
        }
    };
    let numerator: Vec<String> = terms
        .iter()
        .filter(|(_, p)| *p > 0)
        .map(|&(i, p)| term((i, p)))
        .collect();
    let denominator: Vec<String> = terms
        .iter()
        .filter(|(_, p)| *p < 0)
        .map(|&(i, p)| term((i, -p)))
        .collect();
    let numerator = if numerator.is_empty() {
        "1".to_string()
    } else {
        numerator.join("*")
    };
    if denominator.is_empty() {
        numerator
    } else {
        format!("{numerator}/{}", denominator.join("*"))
    }
}

/// How many base units one of `terms` is.
fn base_factor(terms: &Terms) -> f64 {
    terms
        .iter()
        .map(|&(index, power)| {
            let (symbol, dimension) = &POOL[index];
            let base = base_symbol(dimension).unwrap();
            library().convert(1.0, symbol, base).unwrap().powi(power)
        })
        .product()
}

fn exponents(terms: &Terms) -> BTreeMap<BaseDimension, i32> {
    let mut exponents = BTreeMap::new();
    for &(index, power) in terms {
        *exponents.entry(POOL[index].1.clone()).or_insert(0) += power;
    }
    exponents.retain(|_, p| *p != 0);
    exponents
}

fn power() -> impl Strategy<Value = i32> {
    prop_oneof![4 => Just(1), 1 => Just(2), 1 => Just(-1), 1 => Just(3), 1 => Just(-2)]
}

/// One to three terms.
fn terms() -> impl Strategy<Value = Terms> {
    proptest::collection::vec((pool_index(), power()), 1..4)
}

/// Another symbol of the same dimension as pool unit `index`.
fn same_dimension(index: usize) -> impl Strategy<Value = usize> {
    let group: Vec<usize> = pool_groups()
        .into_iter()
        .find(|group| group.contains(&index))
        .unwrap();
    proptest::sample::select(group)
}

/// A unit of the same dimension as `terms`: every symbol replaced by one of
/// its dimension, and (if `reorder`) the terms written in reverse order, so
/// both same-shape and different-shape conversions are exercised.
fn compatible_with(terms: Terms) -> impl Strategy<Value = Terms> {
    let replacements: Vec<_> = terms.iter().map(|&(i, _)| same_dimension(i)).collect();
    (replacements, any::<bool>()).prop_map(move |(symbols, reorder)| {
        let mut out: Terms = symbols
            .into_iter()
            .zip(&terms)
            .map(|(symbol, &(_, power))| (symbol, power))
            .collect();
        if reorder {
            out.reverse();
        }
        out
    })
}

fn compatible_pair() -> impl Strategy<Value = (Terms, Terms)> {
    terms().prop_flat_map(|a| (Just(a.clone()), compatible_with(a)))
}

fn compatible_triple() -> impl Strategy<Value = (Terms, Terms, Terms)> {
    terms().prop_flat_map(|a| {
        (
            Just(a.clone()),
            compatible_with(a.clone()),
            compatible_with(a),
        )
    })
}

const TOLERANCE: f64 = 1e-9;

proptest! {
    #![proptest_config(cases(256))]

    /// A compound conversion is the ratio of the two units' values in base
    /// units: the factors of the symbols compose.
    #[test]
    fn compound_units_convert_by_their_symbols((a, b) in compatible_pair(), x in magnitude()) {
        let converter = Converter::new(library());
        let (from, to) = (text(&a), text(&b));
        let converted = converter.convert(x, &from, &to);
        prop_assert!(converted.is_ok(), "{} -> {}: {:?}", from, to, converted);
        let value = converted.clone().unwrap();
        let expected = x * base_factor(&a) / base_factor(&b);
        prop_assert!(
            close(value, expected, TOLERANCE),
            "{} {} -> {}: {} (expected {})", x, from, to, value, expected
        );
        // Parsed units convert the same way.
        let parsed = converter.convert_unit(
            x,
            &parse_unit(&from, library()).unwrap(),
            &parse_unit(&to, library()).unwrap(),
        );
        prop_assert_eq!(parsed, converted);
    }

    /// There and back returns the starting value.
    #[test]
    fn round_trips_return_the_value((a, b) in compatible_pair(), x in magnitude()) {
        let converter = Converter::new(library());
        let (from, to) = (text(&a), text(&b));
        let there = converter.convert(x, &from, &to).unwrap();
        let back = converter.convert(there, &to, &from).unwrap();
        prop_assert!(close(back, x, TOLERANCE), "{} {} -> {} {} -> {}", x, from, there, to, back);
    }

    /// a -> b -> c equals a -> c.
    #[test]
    fn conversions_compose((a, b, c) in compatible_triple(), x in magnitude()) {
        let converter = Converter::new(library());
        let (a, b, c) = (text(&a), text(&b), text(&c));
        let direct = converter.convert(x, &a, &c).unwrap();
        let via = converter.convert(converter.convert(x, &a, &b).unwrap(), &b, &c).unwrap();
        prop_assert!(close(direct, via, TOLERANCE), "{} {} -> {}: {} direct, {} via {}", x, a, c, direct, via, b);
    }

    /// Units of different dimensions are always the typed error, never a
    /// number, simple or compound, whatever the value.
    #[test]
    fn different_dimensions_are_always_the_typed_error(
        a in terms(),
        b in terms(),
        x in prop_oneof![magnitude(), Just(0.0), Just(f64::NAN)],
    ) {
        prop_assume!(exponents(&a) != exponents(&b));
        let converter = Converter::new(library());
        let (from, to) = (text(&a), text(&b));
        let result = converter.convert(x, &from, &to);
        prop_assert!(
            matches!(result, Err(ConversionError::Incompatible { .. })),
            "{} -> {}: {:?}", from, to, result
        );
        let parsed = converter.convert_unit(
            x,
            &parse_unit(&from, library()).unwrap(),
            &parse_unit(&to, library()).unwrap(),
        );
        prop_assert!(matches!(parsed, Err(ConversionError::Incompatible { .. })), "{:?}", parsed);
    }

    /// Temperatures convert with their offsets and round-trip.
    #[test]
    fn temperatures_round_trip(
        a in proptest::sample::select(TEMPERATURES.to_vec()),
        b in proptest::sample::select(TEMPERATURES.to_vec()),
        x in -500.0..5000.0f64,
    ) {
        let converter = Converter::new(library());
        let there = converter.convert(x, a, b).unwrap();
        prop_assert_eq!(Some(there), library().convert(x, a, b));
        let back = converter.convert(there, b, a).unwrap();
        prop_assert!(close(back, x, 1e-12), "{} {} -> {} {} -> {}", x, a, there, b, back);
    }

    /// The cancellation ratio between two symbols is the conversion of one.
    #[test]
    fn ratios_agree_with_conversion((a, b) in compatible_pair_of_symbols()) {
        let converter = Converter::new(library());
        let (a, b) = (POOL[a].0, POOL[b].0);
        let ratio = converter.ratio(a, b).unwrap();
        prop_assert!(close(ratio.powi(1), converter.convert(1.0, a, b).unwrap(), 1e-12));
    }
}

fn compatible_pair_of_symbols() -> impl Strategy<Value = (usize, usize)> {
    prop_support::compatible_pair()
}

#[test]
fn exact_factors_stay_exact() {
    let converter = Converter::new(library());
    assert_eq!(converter.convert(1.0, "mi", "yd"), Ok(1760.0));
    assert_eq!(converter.convert(1760.0, "yd", "mi"), Ok(1.0));
    assert_eq!(converter.convert(36.0, "in", "yd"), Ok(1.0));
    assert_eq!(converter.convert(1.0, "TB", "MB"), Ok(1_048_576.0));
    assert_eq!(converter.ratio("ft", "in"), Some(Ratio::Exact(12, 1)));
    assert_eq!(converter.ratio("m", "ft"), Some(Ratio::Exact(1250, 381)));
}

#[test]
fn identity_and_temperature_offsets() {
    let converter = Converter::new(library());
    assert_eq!(converter.convert(42.0, "m", "m"), Ok(42.0));
    assert_eq!(converter.convert(5.0, "apples", "apples"), Ok(5.0));
    assert_eq!(converter.convert(0.0, "C", "F"), Ok(32.0));
    assert_eq!(converter.convert(100.0, "C", "F"), Ok(212.0));
    assert_eq!(converter.convert(0.0, "C", "K"), Ok(273.15));
    // Inside a compound unit a temperature is a difference of degrees:
    // it converts by the size of the degree, without the offset, whatever
    // order the unit is written in.
    let near = |got: Result<f64, ConversionError>, want: f64| {
        assert!(
            got.as_ref().is_ok_and(|g| (g - want).abs() < 1e-12),
            "{got:?} vs {want}"
        )
    };
    near(converter.convert(1.0, "C/s", "F/s"), 1.8);
    near(converter.convert(1.8, "F/s", "C/s"), 1.0);
    near(converter.convert(1.0, "C*s", "s*F"), 1.8);
    near(converter.convert(0.0, "C/s", "F/s"), 0.0);
    near(converter.convert(5.0, "K/m", "C/m"), 5.0);
    // Offsets never become cancellation ratios.
    assert_eq!(converter.ratio("C", "F"), None);
}

#[test]
fn errors_say_why() {
    let converter = Converter::new(library());
    assert_eq!(
        converter.convert(1.0, "m", "s"),
        Err(ConversionError::Incompatible {
            from: "m".into(),
            to: "s".into()
        })
    );
    // An unknown symbol is its own dimension, so it converts only to itself.
    assert!(matches!(
        converter.convert(1.0, "apples", "pears"),
        Err(ConversionError::Incompatible { .. })
    ));
    // `tok` is a token count, like `Tok`, but the library has no factor for it.
    assert_eq!(
        converter.convert(1.0, "tok", "Tok"),
        Err(ConversionError::UnknownUnit("tok".into()))
    );
    assert!(matches!(
        converter.convert(1.0, "Tok", "B"),
        Err(ConversionError::Incompatible { .. })
    ));
}

#[test]
fn currency_signs_are_codes() {
    let converter = Converter::new(library());
    assert_eq!(converter.convert(5.0, "$", "USD"), Ok(5.0));
    assert_eq!(converter.convert(5.0, "GB/$", "GB/USD"), Ok(5.0));
    assert!(close(
        converter.convert(100.0, "€", "USD").unwrap(),
        108.0,
        1e-12
    ));
}

/// Rates per US dollar, for one currency.
struct OneRate(&'static str, f64);

impl RateSource for OneRate {
    fn units_per_usd(&self, currency: &str) -> Option<f64> {
        (currency == self.0).then_some(self.1)
    }
}

#[test]
fn a_rate_source_overrides_the_library_rates() {
    let library = library();
    let rates = OneRate("EUR", 0.5);
    let with_rates = Converter::with_rates(library, &rates);
    let fixed = Converter::new(library);

    assert!(close(
        fixed.convert(100.0, "EUR", "USD").unwrap(),
        108.0,
        1e-12
    ));
    assert!(close(
        with_rates.convert(100.0, "EUR", "USD").unwrap(),
        200.0,
        1e-12
    ));
    assert!(close(
        with_rates.convert(10.0, "EUR/hr", "USD/hr").unwrap(),
        20.0,
        1e-12
    ));
    // A currency without a rate falls back to the library.
    assert!(close(
        with_rates.convert(100.0, "GBP", "USD").unwrap(),
        127.0,
        1e-12
    ));
    assert!(close(
        with_rates.convert(100.0, "EUR", "GBP").unwrap(),
        100.0 / 0.5 / 1.27,
        1e-12
    ));
    // Other units are untouched.
    assert!(close(
        with_rates.convert(1.0, "mi", "km").unwrap(),
        1.609344,
        1e-12
    ));
    assert!(matches!(
        with_rates.convert(1.0, "USD", "m"),
        Err(ConversionError::Incompatible { .. })
    ));
    // The cancellation ratio follows the same rates.
    assert!(close(
        with_rates.ratio("EUR", "USD").unwrap().powi(1),
        2.0,
        1e-12
    ));
}

#[test]
fn a_currency_with_a_rate_is_a_currency() {
    let library = library();
    let rates = OneRate("JPY", 149.5);
    let with_rates = Converter::with_rates(library, &rates);
    assert!(close(
        with_rates.convert(1000.0, "USD", "JPY").unwrap(),
        149_500.0,
        1e-12
    ));
    // Without a rate the library does not know `JPY`: it is its own unit.
    assert!(matches!(
        Converter::new(library).convert(1000.0, "USD", "JPY"),
        Err(ConversionError::Incompatible { .. })
    ));
}
