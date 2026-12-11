//! Display conversion: what a stored value looks like under a display
//! preference.
//!
//! A cell's storage unit never changes as a side effect of display. These
//! pure functions take a stored value and its unit text, the display
//! preference (As Entered, Metric, Imperial), the user's unit preferences
//! and the unit library, and say which unit to show and the value in it.
//!
//! Units are read with [`UnitTerms`], the same tokenizer the unit parser
//! uses, so `ft^2/s`, `kg*m/s^2` and `USD/GB/month` are understood the same
//! way here as in a formula.
//!
//! **Currency rates.** Display conversion between two currencies uses the
//! rates in [`UnitPreferences::currency_rates`] (units per US dollar): a
//! rate set there overrides the unit library's fixed rate for that
//! currency, and a currency without one falls back to the library. Formula
//! arithmetic does not use these rates: formulas (`=A1 + 5USD`, `CONVERT`)
//! keep the library's fixed rates, so changing a rate changes what is shown,
//! never what is stored. Whether formulas should follow the workbook's rates
//! too is an open decision for the owner.

use crate::core::settings::UnitPreferences;
use crate::core::units::{symbol_dimension, BaseDimension, UnitLibrary, UnitTerm, UnitTerms};
use crate::core::workbook::DisplayPreference;

/// A value as it should be shown: the converted number and the unit text
/// (internal notation such as `m^2`; see [`format_unit`] for the pretty form).
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayValue {
    pub value: f64,
    pub unit: String,
}

/// The value and unit to show for a stored number, or `None` to show it as
/// stored (no preferred unit applies, or the conversion is not possible).
pub fn display_value(
    value: f64,
    storage_unit: &str,
    preference: DisplayPreference,
    preferences: &UnitPreferences,
    library: &UnitLibrary,
) -> Option<DisplayValue> {
    let unit = display_unit(storage_unit, preference, preferences, library)?;
    let value = convert_with(value, storage_unit, &unit, library, Some(preferences))?;
    Some(DisplayValue { value, unit })
}

/// The unit a stored unit is shown in under a display preference, or `None`
/// when it is shown as stored.
///
/// Each symbol is replaced by the preferred unit of its dimension
/// ([`preferred_unit`]); operators and exponents are kept. One rule is
/// specific to rates: a time unit written in a denominator without an
/// exponent (`$/hr`, `USD/GB/month`) uses `time_rate_unit`. A time unit with
/// an exponent (`mi/hr^2`), or in a unit whose numerator has an exponent
/// (`ft^2/s`), uses the ordinary metric or imperial time unit.
///
/// A compound unit always yields `Some`, even when nothing changes (so As
/// Entered shows `m/s` as `m/s`); a plain symbol yields `None` when it is
/// already the preferred unit.
pub fn display_unit(
    storage_unit: &str,
    preference: DisplayPreference,
    preferences: &UnitPreferences,
    library: &UnitLibrary,
) -> Option<String> {
    if !is_compound_text(storage_unit) {
        return preferred_unit(storage_unit, preference, preferences, library);
    }

    let terms = UnitTerms::split(storage_unit);
    // `ft^2/s` is a physical quantity, not a per-period rate.
    let numerator_has_exponent = terms
        .terms
        .iter()
        .any(|term| !term.in_denominator && term.exponent.is_some());
    Some(terms.to_text_with(|term| {
        display_symbol(
            term,
            !numerator_has_exponent,
            preference,
            preferences,
            library,
        )
        .unwrap_or_else(|| term.symbol.clone())
    }))
}

fn display_symbol(
    term: &UnitTerm,
    rates_apply: bool,
    preference: DisplayPreference,
    preferences: &UnitPreferences,
    library: &UnitLibrary,
) -> Option<String> {
    let is_rate_period = rates_apply
        && term.in_denominator
        && term.exponent.is_none()
        && preference != DisplayPreference::AsEntered
        && symbol_dimension(&term.symbol, library) == Some(BaseDimension::Time);
    if is_rate_period {
        return Some(preferences.time_rate_unit.clone());
    }
    preferred_unit(&term.symbol, preference, preferences, library)
}

/// The preferred unit for a single symbol under a display preference, or
/// `None` when the symbol is already preferred, has no preference (custom
/// units, `%`) or the preference is As Entered.
pub fn preferred_unit(
    symbol: &str,
    preference: DisplayPreference,
    preferences: &UnitPreferences,
    library: &UnitLibrary,
) -> Option<String> {
    let metric = match preference {
        DisplayPreference::AsEntered => return None,
        DisplayPreference::Metric => true,
        DisplayPreference::Imperial => false,
    };
    let preferred = match symbol_dimension(symbol, library)? {
        BaseDimension::Length if metric => &preferences.metric_length,
        BaseDimension::Length => &preferences.imperial_length,
        BaseDimension::Mass if metric => &preferences.metric_mass,
        BaseDimension::Mass => &preferences.imperial_mass,
        BaseDimension::Time if metric => &preferences.metric_time,
        BaseDimension::Time => &preferences.imperial_time,
        BaseDimension::Temperature if metric => &preferences.metric_temperature,
        BaseDimension::Temperature => &preferences.imperial_temperature,
        BaseDimension::Currency => &preferences.currency,
        BaseDimension::DigitalStorage => &preferences.digital_storage_unit,
        BaseDimension::Custom(_) => return None,
    };
    (symbol != preferred.as_str()).then(|| preferred.clone())
}

/// Convert a value between two units of the same shape.
///
/// Plain symbols convert through the library (temperature offsets
/// included). Compound units convert term by term: both units must have the
/// same number of terms, in the same places (numerator or denominator) with
/// the same exponents, as [`display_unit`] produces. Currency symbols `$`,
/// `€` and `£` are read as USD, EUR and GBP. Time units in a denominator use
/// fixed rate factors (a month is 730 hours, a quarter 2190, a year 8760).
///
/// Currencies convert at the library's fixed rates; [`display_value`] uses
/// [`convert_value_for_display`], which applies the user's rates.
///
/// Returns `None` when the units cannot be converted.
pub fn convert_value(value: f64, from: &str, to: &str, library: &UnitLibrary) -> Option<f64> {
    convert_with(value, from, to, library, None)
}

/// [`convert_value`] for display: between two currencies, a rate set in
/// `preferences.currency_rates` overrides the library's fixed rate (see the
/// module documentation). Not for formula arithmetic.
pub fn convert_value_for_display(
    value: f64,
    from: &str,
    to: &str,
    preferences: &UnitPreferences,
    library: &UnitLibrary,
) -> Option<f64> {
    convert_with(value, from, to, library, Some(preferences))
}

fn convert_with(
    value: f64,
    from: &str,
    to: &str,
    library: &UnitLibrary,
    rates: Option<&UnitPreferences>,
) -> Option<f64> {
    if from == to {
        return Some(value);
    }
    if !is_compound_text(from) && !is_compound_text(to) {
        if let Some(factor) = user_currency_factor(from, to, rates, library) {
            return Some(value * factor);
        }
        return library.convert(value, normalize_currency(from), normalize_currency(to));
    }

    let from_terms = UnitTerms::split(from).terms;
    let to_terms = UnitTerms::split(to).terms;
    if from_terms.len() != to_terms.len() {
        return None;
    }

    let mut factor = 1.0;
    for (source, target) in from_terms.iter().zip(&to_terms) {
        if source.in_denominator != target.in_denominator || source.power != target.power {
            return None;
        }
        let term_factor = term_factor(source, target, library, rates)?.powi(source.power);
        if source.in_denominator {
            factor /= term_factor;
        } else {
            factor *= term_factor;
        }
    }
    Some(value * factor)
}

/// How many `target` units one `source` unit is.
fn term_factor(
    source: &UnitTerm,
    target: &UnitTerm,
    library: &UnitLibrary,
    rates: Option<&UnitPreferences>,
) -> Option<f64> {
    if source.symbol == target.symbol {
        return Some(1.0);
    }
    if let Some(factor) = user_currency_factor(&source.symbol, &target.symbol, rates, library) {
        return Some(factor);
    }
    if source.in_denominator {
        if let (Some(from), Some(to)) = (rate_hours(&source.symbol), rate_hours(&target.symbol)) {
            return Some(from / to);
        }
    }
    library.convert(
        1.0,
        normalize_currency(&source.symbol),
        normalize_currency(&target.symbol),
    )
}

/// How many `to` one `from` is, when both are currencies and at least one
/// has a user rate; `None` leaves the conversion to the library.
///
/// Rates are units per US dollar. A currency without a user rate uses the
/// library's rate from USD; a symbol that is neither (not a currency) makes
/// this `None`.
fn user_currency_factor(
    from: &str,
    to: &str,
    preferences: Option<&UnitPreferences>,
    library: &UnitLibrary,
) -> Option<f64> {
    let preferences = preferences?;
    let (from, to) = (normalize_currency(from), normalize_currency(to));
    if from == to {
        return None;
    }
    let (user_from, user_to) = (
        preferences.currency_rate(from),
        preferences.currency_rate(to),
    );
    if user_from.is_none() && user_to.is_none() {
        return None;
    }
    let per_dollar = |code: &str, user: Option<f64>| {
        user.or_else(|| {
            (symbol_dimension(code, library) == Some(BaseDimension::Currency))
                .then(|| library.convert(1.0, "USD", code))
                .flatten()
        })
    };
    Some(per_dollar(to, user_to)? / per_dollar(from, user_from)?)
}

/// Hours in a time unit, with the fixed period lengths used for rates.
fn rate_hours(symbol: &str) -> Option<f64> {
    match symbol {
        "s" => Some(1.0 / 3600.0),
        "min" => Some(1.0 / 60.0),
        "hr" | "h" => Some(1.0),
        "day" => Some(24.0),
        "month" => Some(730.0),    // average month, 30.42 days
        "quarter" => Some(2190.0), // 3 months
        "year" => Some(8760.0),    // 365 days
        _ => None,
    }
}

/// The library symbol for a currency sign (`$` is `USD`).
fn normalize_currency(symbol: &str) -> &str {
    match symbol {
        "$" => "USD",
        "€" => "EUR",
        "£" => "GBP",
        other => other,
    }
}

/// Whether unit text has an operator or exponent (`*`, `/` or `^`).
fn is_compound_text(unit: &str) -> bool {
    unit.contains(['*', '/', '^'])
}

/// Format unit text for display: `ft^2` becomes `ft²`, `ft^3` becomes
/// `ft³`, `ft*ft` becomes `ft²` and other products use `·` (`kg·m`).
pub fn format_unit(unit: &str) -> String {
    if let Some(pos) = unit.find("^2") {
        let base = &unit[..pos];
        let rest = &unit[pos + 2..];
        return if rest.is_empty() {
            format!("{}²", base)
        } else {
            format!("{}²{}", base, format_unit(rest))
        };
    }

    if let Some(pos) = unit.find("^3") {
        let base = &unit[..pos];
        let rest = &unit[pos + 2..];
        return if rest.is_empty() {
            format!("{}³", base)
        } else {
            format!("{}³{}", base, format_unit(rest))
        };
    }

    if let Some((left, right)) = unit.split_once('*') {
        return if left == right {
            format!("{}²", left)
        } else {
            format!("{}·{}", left, right)
        };
    }

    unit.to_string()
}

/// A unit and the two parts either side of its first `*` (or, failing that,
/// its first `/`), for listing the units in use: `ft^2/s` gives `ft^2/s`,
/// `ft^2` and `s`. Dimensionless units (empty or `1`) give nothing.
pub fn unit_and_parts(unit: &str) -> Vec<String> {
    if unit.is_empty() || unit == "1" {
        return Vec::new();
    }
    let mut units = vec![unit.to_string()];
    if let Some((left, right)) = unit.split_once('*').or_else(|| unit.split_once('/')) {
        units.push(left.to_string());
        units.push(right.to_string());
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Within 1e-5 relative: the library's own factors are rounded (a mile
    /// is 1609.34 m by one path and 5280 ft = 1609.344 m by another).
    fn close(actual: Option<f64>, expected: f64) -> bool {
        actual.is_some_and(|value| (value - expected).abs() <= 1e-5 * expected.abs())
    }

    fn metric(unit: &str, prefs: &UnitPreferences) -> Option<String> {
        display_unit(unit, DisplayPreference::Metric, prefs, &UnitLibrary::new())
    }

    #[test]
    fn simple_units_use_the_preferred_unit() {
        let prefs = UnitPreferences::default();
        let library = UnitLibrary::new();
        assert_eq!(metric("ft", &prefs), Some("m".to_string()));
        assert_eq!(metric("m", &prefs), None);
        assert_eq!(metric("miles", &prefs), Some("m".to_string()));
        assert_eq!(metric("$", &prefs), Some("USD".to_string()));
        assert_eq!(metric("apples", &prefs), None);
        assert_eq!(metric("%", &prefs), None);
        assert_eq!(
            display_unit("m", DisplayPreference::Imperial, &prefs, &library),
            Some("ft".to_string())
        );
        assert_eq!(
            display_unit("ft", DisplayPreference::AsEntered, &prefs, &library),
            None
        );
    }

    #[test]
    fn compound_units_keep_their_shape() {
        let prefs = UnitPreferences::default();
        assert_eq!(metric("ft^2", &prefs), Some("m^2".to_string()));
        assert_eq!(metric("1/ft^2", &prefs), Some("1/m^2".to_string()));
        assert_eq!(metric("ft*ft", &prefs), Some("m*m".to_string()));
        assert_eq!(metric("$/ft^2", &prefs), Some("USD/m^2".to_string()));
        assert_eq!(metric("mi/hr^2", &prefs), Some("m/s^2".to_string()));
        assert_eq!(metric("ft^2/s", &prefs), Some("m^2/s".to_string()));
        assert_eq!(metric("kg*m/s^2", &prefs), Some("kg*m/s^2".to_string()));
        assert_eq!(
            metric("USD/GB/month", &prefs),
            Some("USD/GB/hr".to_string())
        );
    }

    #[test]
    fn as_entered_compound_units_are_shown_unchanged() {
        let prefs = UnitPreferences::default();
        let library = UnitLibrary::new();
        assert_eq!(
            display_unit("ft/s", DisplayPreference::AsEntered, &prefs, &library),
            Some("ft/s".to_string())
        );
        assert_eq!(
            display_unit("$/month", DisplayPreference::AsEntered, &prefs, &library),
            Some("$/month".to_string())
        );
    }

    #[test]
    fn rate_periods_use_the_time_rate_unit() {
        let prefs = UnitPreferences {
            time_rate_unit: "month".to_string(),
            ..Default::default()
        };
        assert_eq!(metric("$/hr", &prefs), Some("USD/month".to_string()));
        // Every period in a denominator is a rate period.
        assert_eq!(metric("$/GB*hr", &prefs), Some("USD/GB*month".to_string()));
        // A time unit with an exponent is not a rate period, nor is one under
        // a numerator with an exponent.
        assert_eq!(metric("mi/hr^2", &prefs), Some("m/s^2".to_string()));
        assert_eq!(metric("ft^2/s", &prefs), Some("m^2/s".to_string()));
        assert_eq!(metric("ft*ft/s", &prefs), Some("m*m/month".to_string()));
    }

    #[test]
    fn converts_compound_units_term_by_term() {
        let library = UnitLibrary::new();
        let foot = 0.3048;
        assert!(close(
            convert_value(100.0, "ft^2", "m^2", &library),
            100.0 * foot * foot
        ));
        assert!(close(
            convert_value(10.0, "ft^3", "m^3", &library),
            10.0 * foot.powi(3)
        ));
        assert!(close(
            convert_value(1.0, "1/ft^2", "1/m^2", &library),
            1.0 / (foot * foot)
        ));
        assert!(close(
            convert_value(15.0, "$/ft^2", "USD/m^2", &library),
            15.0 / (foot * foot)
        ));
        assert!(close(
            convert_value(50.0, "ft^2/s", "m^2/s", &library),
            50.0 * foot * foot
        ));
        assert!(close(
            convert_value(10.0, "ft*ft", "m*m", &library),
            10.0 * foot * foot
        ));
        assert!(close(
            convert_value(1.0, "mi/hr^2", "km/s^2", &library),
            1.609344 / 12_960_000.0
        ));
        assert!(close(
            convert_value(1.0, "lb*ft/s^2", "kg*m/s^2", &library),
            0.45359237 * foot
        ));
    }

    #[test]
    fn converts_rates_with_fixed_period_lengths() {
        let library = UnitLibrary::new();
        assert!(close(
            convert_value(30_000.0, "$/quarter", "$/year", &library),
            120_000.0
        ));
        assert!(close(
            convert_value(100.0, "$/hr", "USD/month", &library),
            73_000.0
        ));
        assert!(close(
            convert_value(1.0, "$/quarter", "$/hr", &library),
            1.0 / 2190.0
        ));
        // Every term after the first `/` is a denominator.
        assert!(close(
            convert_value(3600.0, "$/GB*hr", "$/GB*s", &library),
            1.0
        ));
        assert!(close(
            convert_value(73.0, "USD/GB/month", "USD/GB/hr", &library),
            0.1
        ));
        // Currency signs are read as codes in any position.
        assert!(close(convert_value(5.0, "GB/$", "GB/USD", &library), 5.0));
    }

    #[test]
    fn plain_symbols_convert_through_the_library() {
        let library = UnitLibrary::new();
        assert!(close(convert_value(1.0, "mi", "km", &library), 1.609344));
        assert!(close(convert_value(100.0, "C", "F", &library), 212.0));
        assert!(close(convert_value(5.0, "$", "USD", &library), 5.0));
        assert_eq!(convert_value(5.0, "apples", "apples", &library), Some(5.0));
        assert_eq!(convert_value(5.0, "m", "s", &library), None);
    }

    #[test]
    fn mismatched_shapes_do_not_convert() {
        let library = UnitLibrary::new();
        assert_eq!(convert_value(1.0, "ft^2", "m^3", &library), None);
        assert_eq!(convert_value(1.0, "ft*ft", "m^2", &library), None);
        assert_eq!(convert_value(1.0, "m/s", "m*s", &library), None);
    }

    #[test]
    fn display_value_converts_or_declines() {
        let prefs = UnitPreferences::default();
        let library = UnitLibrary::new();
        let shown = display_value(1.0, "mi", DisplayPreference::Metric, &prefs, &library).unwrap();
        assert_eq!(shown.unit, "m");
        assert!(close(Some(shown.value), 1609.344));
        assert_eq!(
            display_value(1.0, "m", DisplayPreference::Metric, &prefs, &library),
            None
        );
        // A preferred unit exists but the conversion does not (`€` is not in the library).
        assert_eq!(
            display_value(1.0, "€", DisplayPreference::Metric, &prefs, &library),
            None
        );
    }

    #[test]
    fn display_uses_the_users_currency_rates() {
        let library = UnitLibrary::new();
        let mut prefs = UnitPreferences::default();

        // Out of the box the display rates are the library's.
        let shown =
            display_value(100.0, "EUR", DisplayPreference::Metric, &prefs, &library).unwrap();
        assert_eq!(shown.unit, "USD");
        assert!(close(Some(shown.value), 108.0));

        // A user rate overrides the library's for that currency.
        prefs.set_currency_rate("EUR".into(), 0.5).unwrap();
        let shown =
            display_value(100.0, "EUR", DisplayPreference::Metric, &prefs, &library).unwrap();
        assert!(close(Some(shown.value), 200.0));
        let shown =
            display_value(10.0, "EUR/hr", DisplayPreference::Metric, &prefs, &library).unwrap();
        assert_eq!(shown.unit, "USD/hr");
        assert!(close(Some(shown.value), 20.0));

        // A currency without a user rate falls back to the library.
        prefs.currency_rates.remove("GBP");
        assert!(close(
            convert_value_for_display(100.0, "GBP", "USD", &prefs, &library),
            127.0
        ));
        assert!(close(
            convert_value_for_display(127.0, "USD", "GBP", &prefs, &library),
            100.0
        ));

        // Plain conversion and non-currency units are untouched.
        assert!(close(convert_value(100.0, "EUR", "USD", &library), 108.0));
        assert_eq!(
            convert_value_for_display(1.0, "USD", "m", &prefs, &library),
            None
        );
        assert!(close(
            convert_value_for_display(1.0, "mi", "km", &prefs, &library),
            1.609344
        ));
    }

    #[test]
    fn formats_units_for_display() {
        assert_eq!(format_unit("ft^2"), "ft²");
        assert_eq!(format_unit("m^3/s"), "m³/s");
        assert_eq!(format_unit("1/m^2"), "1/m²");
        assert_eq!(format_unit("ft*ft"), "ft²");
        assert_eq!(format_unit("kg*m"), "kg·m");
        assert_eq!(format_unit("m/s"), "m/s");
    }

    #[test]
    fn lists_a_unit_and_its_parts() {
        assert_eq!(unit_and_parts("ft^2/s"), vec!["ft^2/s", "ft^2", "s"]);
        assert_eq!(unit_and_parts("kg*m/s^2"), vec!["kg*m/s^2", "kg", "m/s^2"]);
        assert_eq!(unit_and_parts("m"), vec!["m"]);
        assert!(unit_and_parts("").is_empty());
        assert!(unit_and_parts("1").is_empty());
    }
}
