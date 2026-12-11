//! Shared generators and oracles for the property-based test suites
//! (`prop_*.rs`). Each suite uses only part of this module.
#![allow(dead_code)]

use proptest::prelude::*;
use std::collections::BTreeMap;
use unicel_lib::core::formula::EvalResult;
use unicel_lib::core::units::algebra::extract_unit_symbols;
use unicel_lib::core::units::{BaseDimension, Unit, UnitLibrary};

/// Library units used by the multiplicative and additive properties, with
/// the dimension each one has. Temperature is kept apart (its conversions
/// have offsets, so it has no meaningful product or ratio).
///
/// Left out on purpose: `Tok`/`MTok` (the library files tokens under
/// `DigitalStorage`, so they are "compatible" with bytes but no conversion
/// exists; see `token_units_are_compatible_with_bytes_but_not_convertible`
/// in `prop_units.rs`).
pub const POOL: &[(&str, BaseDimension)] = &[
    ("m", BaseDimension::Length),
    ("cm", BaseDimension::Length),
    ("mm", BaseDimension::Length),
    ("km", BaseDimension::Length),
    ("in", BaseDimension::Length),
    ("ft", BaseDimension::Length),
    ("yd", BaseDimension::Length),
    ("mi", BaseDimension::Length),
    ("s", BaseDimension::Time),
    ("min", BaseDimension::Time),
    ("hr", BaseDimension::Time),
    ("h", BaseDimension::Time),
    ("day", BaseDimension::Time),
    ("month", BaseDimension::Time),
    ("quarter", BaseDimension::Time),
    ("year", BaseDimension::Time),
    ("kg", BaseDimension::Mass),
    ("g", BaseDimension::Mass),
    ("mg", BaseDimension::Mass),
    ("lb", BaseDimension::Mass),
    ("oz", BaseDimension::Mass),
    ("USD", BaseDimension::Currency),
    ("EUR", BaseDimension::Currency),
    ("GBP", BaseDimension::Currency),
    ("B", BaseDimension::DigitalStorage),
    ("KB", BaseDimension::DigitalStorage),
    ("MB", BaseDimension::DigitalStorage),
    ("GB", BaseDimension::DigitalStorage),
    ("TB", BaseDimension::DigitalStorage),
];

/// Temperature units (conversions with offsets).
pub const TEMPERATURES: &[&str] = &["C", "F", "K"];

/// The unit every other unit of a dimension is measured against here.
pub fn base_symbol(dimension: &BaseDimension) -> Option<&'static str> {
    match dimension {
        BaseDimension::Length => Some("m"),
        BaseDimension::Mass => Some("kg"),
        BaseDimension::Time => Some("s"),
        BaseDimension::Currency => Some("USD"),
        BaseDimension::DigitalStorage => Some("B"),
        BaseDimension::Temperature | BaseDimension::Custom(_) => None,
    }
}

/// The shared unit library.
pub fn library() -> &'static UnitLibrary {
    static LIBRARY: std::sync::OnceLock<UnitLibrary> = std::sync::OnceLock::new();
    LIBRARY.get_or_init(UnitLibrary::new)
}

/// A library unit by symbol.
pub fn unit(symbol: &str) -> Unit {
    library()
        .get(symbol)
        .unwrap_or_else(|| panic!("unit {symbol} is in the library"))
        .clone()
}

/// `a` and `b` agree to `rel` relative to the larger magnitude (with an
/// absolute floor of `rel` for values near zero).
pub fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs()).max(1.0)
}

/// `a` and `b` agree to `rel` relative to `scale`.
pub fn close_to_scale(a: f64, b: f64, rel: f64, scale: f64) -> bool {
    (a - b).abs() <= rel * scale.abs().max(a.abs()).max(b.abs()).max(1.0)
}

/// Relative tolerance for anything that goes through the library's
/// conversion factors: several are given to 6 significant figures
/// (`m -> in` is 39.3701, `kg -> lb` 2.20462), so a round trip is exact only
/// to about 1e-6.
pub const CONVERSION_TOLERANCE: f64 = 1e-5;

/// Dimension exponents, the oracle's own representation.
pub type Exponents = BTreeMap<BaseDimension, i32>;

/// The oracle's exponent map for one pool unit.
pub fn exponents_of(dimension: &BaseDimension) -> Exponents {
    BTreeMap::from([(dimension.clone(), 1)])
}

/// Add `sign * other` into `into`, dropping zero exponents.
pub fn combine(into: &mut Exponents, other: &Exponents, sign: i32) {
    for (base, power) in other {
        *into.entry(base.clone()).or_insert(0) += sign * power;
    }
    into.retain(|_, p| *p != 0);
}

/// How many base units (`m`, `kg`, `s`, `USD`, `B`) one of `unit` is,
/// computed symbol by symbol from the unit's canonical text.
///
/// `None` when the unit has a symbol the library does not know or cannot
/// convert to its base, which for a result of unit arithmetic is itself a
/// defect.
pub fn si_factor(unit: &Unit) -> Option<f64> {
    if unit.is_dimensionless() {
        return Some(1.0);
    }
    let (numerator, denominator) = extract_unit_symbols(unit);
    let mut factor = 1.0;
    for (symbols, sign) in [(numerator, 1), (denominator, -1)] {
        for (symbol, power) in symbols {
            let known = library().get(&symbol)?;
            let base = base_symbol(known.dimension().as_simple()?)?;
            let one = library().convert(1.0, &symbol, base)?;
            factor *= one.powi(sign * power);
        }
    }
    Some(factor)
}

/// The value of a result in base units.
pub fn si_value(result: &EvalResult) -> Option<f64> {
    Some(result.as_number()? * si_factor(&result.unit)?)
}

/// Index into [`POOL`].
pub fn pool_index() -> impl Strategy<Value = usize> {
    0..POOL.len()
}

/// A well-behaved magnitude: finite, not tiny, bounded.
pub fn magnitude() -> impl Strategy<Value = f64> {
    prop_oneof![
        -1e6..1e6f64,
        -10.0..10.0f64,
        (-1000i32..1000).prop_map(f64::from),
    ]
}

/// A strictly positive, moderate magnitude (for products and powers).
pub fn positive() -> impl Strategy<Value = f64> {
    0.01..100.0f64
}

/// Group the pool by dimension (indices into [`POOL`]).
pub fn pool_groups() -> Vec<Vec<usize>> {
    let mut groups: BTreeMap<BaseDimension, Vec<usize>> = BTreeMap::new();
    for (index, (_, dimension)) in POOL.iter().enumerate() {
        groups.entry(dimension.clone()).or_default().push(index);
    }
    groups.into_values().collect()
}

/// Two pool indices that share a dimension.
pub fn compatible_pair() -> impl Strategy<Value = (usize, usize)> {
    let groups = pool_groups();
    (0..groups.len()).prop_flat_map(move |g| {
        let group = groups[g].clone();
        (
            proptest::sample::select(group.clone()),
            proptest::sample::select(group),
        )
    })
}

/// Two pool indices of different dimensions.
pub fn incompatible_pair() -> impl Strategy<Value = (usize, usize)> {
    (pool_index(), pool_index())
        .prop_filter("different dimensions", |(a, b)| POOL[*a].1 != POOL[*b].1)
}

/// A config with `default` cases, or `PROPTEST_CASES` when it is set (for
/// occasional deep runs: `PROPTEST_CASES=10000 cargo test --test prop_units`).
pub fn cases(default: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(default);
    ProptestConfig::with_cases(cases)
}
