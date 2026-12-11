//! Unit preferences: which unit each dimension is shown in under the Metric
//! and Imperial display modes, the period rates are shown per, the preferred
//! currency and the currency rates used for display.
//!
//! They belong to a workbook (`WorkbookSettings::unit_preferences`) and are
//! saved in its `.usheet` file.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

/// A rejected change to the unit preferences.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum SettingsError {
    #[error("Invalid exchange rate for {currency}: {rate} (it must be a positive, finite number)")]
    InvalidCurrencyRate { currency: String, rate: f64 },
}

/// Metric system variant
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub enum MetricSystem {
    /// CGS: centimeter-gram-second
    CGS,
    /// MKS: meter-kilogram-second
    #[default]
    MKS,
}

impl MetricSystem {
    /// The system named `"CGS"` or `"MKS"` (the names the frontend sends).
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "CGS" => Some(Self::CGS),
            "MKS" => Some(Self::MKS),
            _ => None,
        }
    }

    /// The length unit this system is built on (`cm` or `m`).
    pub fn length_unit(&self) -> &'static str {
        match self {
            Self::CGS => "cm",
            Self::MKS => "m",
        }
    }

    /// The mass unit this system is built on (`g` or `kg`).
    pub fn mass_unit(&self) -> &'static str {
        match self {
            Self::CGS => "g",
            Self::MKS => "kg",
        }
    }
}

/// How many units of each default currency one US dollar buys, for display.
///
/// EUR and GBP are the inverses of the unit library's fixed rates
/// (1 EUR = 1.08 USD, 1 GBP = 1.27 USD), so that out of the box a converted
/// display agrees with formula arithmetic; a test keeps them in step. The
/// library has no JPY, CAD or AUD, so those rates are the UI's starting
/// values only.
const DEFAULT_CURRENCY_RATES: [(&str, f64); 6] = [
    ("USD", 1.0),
    ("EUR", 1.0 / 1.08),
    ("GBP", 1.0 / 1.27),
    ("JPY", 149.50),
    ("CAD", 1.36),
    ("AUD", 1.53),
];

/// Unit preferences for different categories.
///
/// Deserialising fills any missing field with its default, so a file or a
/// caller that predates a field still reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitPreferences {
    /// Metric system choice (CGS or MKS)
    pub metric_system: MetricSystem,

    /// Preferred unit for each base dimension when in Metric mode
    pub metric_length: String, // e.g., "m" or "cm"
    pub metric_mass: String, // e.g., "kg" or "g"
    pub metric_time: String, // e.g., "s"

    /// Preferred unit for each base dimension when in Imperial mode
    pub imperial_length: String, // e.g., "ft" or "in"
    pub imperial_mass: String, // e.g., "lb" or "oz"
    pub imperial_time: String, // e.g., "s" or "hr"

    /// Preferred digital storage unit
    pub digital_storage_unit: String, // e.g., "GB", "MB", "TB"

    /// Preferred time unit for rates (e.g., per hour vs per month)
    pub time_rate_unit: String, // e.g., "hr", "month", "day"

    /// Preferred currency
    pub currency: String, // e.g., "USD", "EUR", "GBP"

    /// Currency rates for display: units of each currency per US dollar,
    /// e.g. {"EUR": 0.92, "GBP": 0.79}. Display conversion between two
    /// currencies uses these where set and the unit library's fixed rate
    /// otherwise (see `core::conversion`). Formula arithmetic always uses the
    /// library's fixed rates.
    pub currency_rates: HashMap<String, f64>,

    /// Temperature preference for metric
    pub metric_temperature: String, // e.g., "C"

    /// Temperature preference for imperial
    pub imperial_temperature: String, // e.g., "F"
}

impl Default for UnitPreferences {
    fn default() -> Self {
        let rates = DEFAULT_CURRENCY_RATES
            .iter()
            .map(|(code, rate)| (code.to_string(), *rate))
            .collect();
        let metric_system = MetricSystem::MKS;

        Self {
            metric_length: metric_system.length_unit().to_string(),
            metric_mass: metric_system.mass_unit().to_string(),
            metric_system,
            metric_time: "s".to_string(),
            imperial_length: "ft".to_string(),
            imperial_mass: "lb".to_string(),
            imperial_time: "s".to_string(),
            digital_storage_unit: "GB".to_string(),
            time_rate_unit: "hr".to_string(),
            currency: "USD".to_string(),
            currency_rates: rates,
            metric_temperature: "C".to_string(),
            imperial_temperature: "F".to_string(),
        }
    }
}

impl UnitPreferences {
    /// Get the preferred display unit for a given base dimension and display mode
    pub fn get_preferred_unit(&self, base_dimension: &str, is_metric: bool) -> String {
        match (base_dimension, is_metric) {
            ("Length", true) => match self.metric_system {
                MetricSystem::CGS => MetricSystem::CGS.length_unit().to_string(),
                MetricSystem::MKS => self.metric_length.clone(),
            },
            ("Length", false) => self.imperial_length.clone(),
            ("Mass", true) => match self.metric_system {
                MetricSystem::CGS => MetricSystem::CGS.mass_unit().to_string(),
                MetricSystem::MKS => self.metric_mass.clone(),
            },
            ("Mass", false) => self.imperial_mass.clone(),
            ("Time", true) => self.metric_time.clone(),
            ("Time", false) => self.imperial_time.clone(),
            ("Temperature", true) => self.metric_temperature.clone(),
            ("Temperature", false) => self.imperial_temperature.clone(),
            ("Currency", _) => self.currency.clone(),
            ("DigitalStorage", _) => self.digital_storage_unit.clone(),
            _ => base_dimension.to_string(),
        }
    }

    /// Choose the metric system, and make its base length and mass units
    /// (`cm`/`g` for CGS, `m`/`kg` for MKS) the preferred metric units.
    pub fn set_metric_system(&mut self, system: MetricSystem) {
        self.metric_length = system.length_unit().to_string();
        self.metric_mass = system.mass_unit().to_string();
        self.metric_system = system;
    }

    /// The display rate set for a currency code (units per US dollar).
    pub fn currency_rate(&self, currency: &str) -> Option<f64> {
        self.currency_rates.get(currency).copied()
    }

    /// Convert a value between two currencies using only these rates
    /// (`None` if either has no rate).
    pub fn convert_currency(&self, value: f64, from: &str, to: &str) -> Option<f64> {
        if from == to {
            return Some(value);
        }

        let from_rate = self.currency_rates.get(from)?;
        let to_rate = self.currency_rates.get(to)?;

        // Convert to USD first, then to target currency
        let usd_value = value / from_rate;
        Some(usd_value * to_rate)
    }

    /// Update a currency conversion rate (units of `currency` per US
    /// dollar). Rejects zero, negative, infinite and NaN rates, which would
    /// make conversions divide by zero or produce nonsense.
    pub fn set_currency_rate(&mut self, currency: String, rate: f64) -> Result<(), SettingsError> {
        Self::check_currency_rate(&currency, rate)?;
        self.currency_rates.insert(currency, rate);
        Ok(())
    }

    /// Check every stored currency rate (for preferences that arrive whole,
    /// for example from the frontend).
    pub fn validate(&self) -> Result<(), SettingsError> {
        let mut rates: Vec<_> = self.currency_rates.iter().collect();
        rates.sort_by(|a, b| a.0.cmp(b.0));
        for (currency, rate) in rates {
            Self::check_currency_rate(currency, *rate)?;
        }
        Ok(())
    }

    fn check_currency_rate(currency: &str, rate: f64) -> Result<(), SettingsError> {
        if rate.is_finite() && rate > 0.0 {
            Ok(())
        } else {
            Err(SettingsError::InvalidCurrencyRate {
                currency: currency.to_string(),
                rate,
            })
        }
    }

    /// Get all available currencies
    pub fn get_currencies(&self) -> Vec<String> {
        let mut currencies: Vec<String> = self.currency_rates.keys().cloned().collect();
        currencies.sort();
        currencies
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_preferences() {
        let prefs = UnitPreferences::default();
        assert_eq!(prefs.metric_system, MetricSystem::MKS);
        assert_eq!(prefs.metric_length, "m");
        assert_eq!(prefs.currency, "USD");
    }

    #[test]
    fn test_get_preferred_unit_mks() {
        let prefs = UnitPreferences::default();
        assert_eq!(prefs.get_preferred_unit("Length", true), "m");
        assert_eq!(prefs.get_preferred_unit("Mass", true), "kg");
        assert_eq!(prefs.get_preferred_unit("Length", false), "ft");
    }

    #[test]
    fn test_get_preferred_unit_cgs() {
        let prefs = UnitPreferences {
            metric_system: MetricSystem::CGS,
            ..Default::default()
        };
        assert_eq!(prefs.get_preferred_unit("Length", true), "cm");
        assert_eq!(prefs.get_preferred_unit("Mass", true), "g");
    }

    #[test]
    fn test_currency_conversion() {
        let prefs = UnitPreferences::default();

        // USD to USD
        assert_eq!(prefs.convert_currency(100.0, "USD", "USD"), Some(100.0));

        // USD to EUR (approximately, depends on rate)
        let eur = prefs.convert_currency(100.0, "USD", "EUR").unwrap();
        assert!((eur - 92.0).abs() < 1.0);

        // EUR to GBP
        let gbp = prefs.convert_currency(100.0, "EUR", "GBP");
        assert!(gbp.is_some());
    }

    #[test]
    fn set_metric_system_sets_the_base_units() {
        let mut prefs = UnitPreferences::default();
        prefs.set_metric_system(MetricSystem::CGS);
        assert_eq!(prefs.metric_system, MetricSystem::CGS);
        assert_eq!(
            (prefs.metric_length.as_str(), prefs.metric_mass.as_str()),
            ("cm", "g")
        );
        prefs.set_metric_system(MetricSystem::MKS);
        assert_eq!(
            (prefs.metric_length.as_str(), prefs.metric_mass.as_str()),
            ("m", "kg")
        );
        assert_eq!(MetricSystem::from_name("CGS"), Some(MetricSystem::CGS));
        assert_eq!(MetricSystem::from_name("cgs"), None);
    }

    #[test]
    fn default_rates_agree_with_the_unit_library() {
        let library = crate::core::units::UnitLibrary::new();
        let prefs = UnitPreferences::default();
        for code in ["USD", "EUR", "GBP"] {
            let library_rate = library.convert(1.0, "USD", code).unwrap();
            let rate = prefs.currency_rate(code).unwrap();
            assert!(
                (rate - library_rate).abs() < 1e-12,
                "{code}: {rate} vs {library_rate}"
            );
        }
    }

    #[test]
    fn missing_fields_deserialize_to_defaults() {
        let prefs: UnitPreferences = serde_json::from_str(r#"{"currency": "EUR"}"#).unwrap();
        assert_eq!(prefs.currency, "EUR");
        assert_eq!(prefs.metric_length, "m");
        assert_eq!(
            prefs.currency_rates,
            UnitPreferences::default().currency_rates
        );
    }

    #[test]
    fn test_set_currency_rate() {
        let mut prefs = UnitPreferences::default();
        prefs.set_currency_rate("CAD".to_string(), 1.35).unwrap();
        assert_eq!(prefs.currency_rates.get("CAD"), Some(&1.35));
    }

    #[test]
    fn test_set_currency_rate_rejects_zero_negative_and_non_finite() {
        let mut prefs = UnitPreferences::default();
        for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(
                prefs.set_currency_rate("CHF".to_string(), rate).is_err(),
                "{rate} accepted"
            );
            assert!(prefs.set_currency_rate("CAD".to_string(), rate).is_err());
        }
        assert_eq!(prefs.currency_rates.get("CHF"), None);
        assert_eq!(prefs.currency_rates.get("CAD"), Some(&1.36));
        assert!(prefs.validate().is_ok());

        prefs.currency_rates.insert("XYZ".to_string(), 0.0);
        assert!(prefs.validate().is_err());
    }
}
