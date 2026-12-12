//! The one unit conversion service.
//!
//! Every conversion of a number from one unit to another goes through a
//! [`Converter`]: what a cell displays under Metric or Imperial, formula
//! arithmetic (`Arithmetic::align`, additions, comparisons, the factor that
//! cancelling units applies), `CONVERT`, the MCP conversion tools and the
//! factors the Excel export writes. The unit library is the table of
//! single-symbol factors; this module is the only code that turns those
//! factors into the conversion of a value between two units, simple or
//! compound.
//!
//! # Interface
//!
//! - [`Converter::convert`] converts a value between two units written as
//!   text (`ft`, `USD/GB/month`, `kg*m/s^2`).
//! - [`Converter::convert_unit`] does the same for two parsed [`Unit`]s and
//!   first checks their dimensions with [`Unit::is_compatible`].
//! - [`Converter::ratio`] is the offset-free factor between two single
//!   symbols, exact where the library's path is exact; unit cancellation in
//!   products and quotients uses it.
//!
//! A conversion either returns the number or a [`ConversionError`] saying
//! why it cannot. The service never falls back to a raw number: whether a
//! failed conversion is an error or a fail-soft warning (D19) is for the
//! caller to decide.
//!
//! # Currency rates
//!
//! A converter reads currency rates from a [`RateSource`] it is given.
//! [`Converter::new`] uses [`LibraryRates`], the unit library's fixed rates;
//! [`Converter::with_rates`] lets a rate source (the workbook's display
//! rates) override them. Formulas use `Converter::new`, display uses the
//! workbook's rates: which rates a caller converts with is the one argument
//! it passes here.
//!
//! # Guarantees
//!
//! - **Compatible** means the same dimension: the two units' exponent maps
//!   (base dimension to net power) are equal, so `m*s` and `s*m`, or `ft*ft`
//!   and `m^2`, are compatible and `m` and `s` are not. Units of different
//!   dimensions are always [`ConversionError::Incompatible`], never a number.
//! - **Identity**: a unit converts to itself unchanged.
//! - **Exactness**: a single symbol converts through the library's own path,
//!   which multiplies exact rational factors as fractions (D42), so `1 mi` is
//!   exactly `1760 yd`. Library factors are exact inverses of each other, so
//!   a round trip returns the starting value up to floating-point rounding.
//!   A spelling the library lists one way only (`meters` to `m`) converts
//!   the other way through the standard unit of its dimension.
//! - **Composition**: a compound unit converts symbol by symbol. When both
//!   units have the same shape (the same number of terms, each in the same
//!   place with the same exponent and dimension) the factor is the product
//!   of the factors of the terms, each raised to its exponent and divided
//!   for terms after the `/`. Otherwise both units are expressed in the
//!   standard unit of each dimension (`m`, `kg`, `s`, `USD`, `B`) and the
//!   value is scaled by the ratio of the two. Either way converting a to b
//!   and b to c gives a to c up to rounding.
//! - **Temperature**: a plain temperature converts with its offset
//!   (`0 C` is `32 F`). Inside a compound unit of the same shape a
//!   temperature term converts by the library's mapping of one degree
//!   (offset included), which is what display and formulas always did;
//!   where the shapes differ a temperature has no single factor and the
//!   conversion is [`ConversionError::NoConversion`].
//! - **Currency signs**: `$`, `€` and `£` are read as `USD`, `EUR`, `GBP`.
//!   A code the rate source has a rate for (`JPY`) is a currency even when
//!   the library does not define it.

use super::{symbol_dimension, BaseDimension, Unit, UnitLibrary, UnitTerm, UnitTerms};
use std::collections::BTreeMap;
use thiserror::Error;

/// Where a converter gets currency rates from.
pub trait RateSource {
    /// Units of `currency` (a code such as `EUR`) one US dollar buys, or
    /// `None` to use the unit library's fixed rate for it.
    fn units_per_usd(&self, currency: &str) -> Option<f64>;
}

/// The unit library's own fixed currency rates (overrides nothing).
#[derive(Debug, Clone, Copy, Default)]
pub struct LibraryRates;

impl RateSource for LibraryRates {
    fn units_per_usd(&self, _currency: &str) -> Option<f64> {
        None
    }
}

/// Why a value cannot be converted.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConversionError {
    /// The units measure different things (`m` and `s`).
    #[error("{from} and {to} have different dimensions")]
    Incompatible { from: String, to: String },
    /// A symbol the unit library has no conversion for (`tok`, `apples`).
    #[error("no conversion is known for the unit {0}")]
    UnknownUnit(String),
    /// A currency without a rate.
    #[error("no rate is known for the currency {0}")]
    NoRate(String),
    /// The units share a dimension but have no linear relation in this
    /// shape (a temperature inside compound units written differently).
    #[error("{from} cannot be converted to {to}")]
    NoConversion { from: String, to: String },
}

/// The factor between two single symbols, as [`Converter::ratio`] gives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ratio {
    /// An exact fraction, numerator over denominator.
    Exact(i64, i64),
    /// A floating-point factor.
    Approximate(f64),
}

impl Ratio {
    /// The factor raised to `power`. An exact ratio raises numerator and
    /// denominator separately and divides once.
    pub fn powi(self, power: i32) -> f64 {
        match self {
            Ratio::Exact(numerator, denominator) => {
                (numerator as f64).powi(power) / (denominator as f64).powi(power)
            }
            Ratio::Approximate(factor) => factor.powi(power),
        }
    }
}

/// Converts values between units with a unit library and a rate source.
/// See the module documentation for what it guarantees.
#[derive(Clone, Copy)]
pub struct Converter<'a> {
    library: &'a UnitLibrary,
    rates: &'a dyn RateSource,
}

impl<'a> Converter<'a> {
    /// A converter that uses the library's fixed currency rates.
    pub fn new(library: &'a UnitLibrary) -> Self {
        Self::with_rates(library, &LibraryRates)
    }

    /// A converter whose currency rates come from `rates` where it has one,
    /// and from the library otherwise.
    pub fn with_rates(library: &'a UnitLibrary, rates: &'a dyn RateSource) -> Self {
        Self { library, rates }
    }

    /// The unit library in use.
    pub fn library(&self) -> &'a UnitLibrary {
        self.library
    }

    /// Express `value`, a quantity in `from`, in `to`.
    ///
    /// Checks the dimensions with [`Unit::is_compatible`], then converts the
    /// units' canonical text with [`Converter::convert`].
    pub fn convert_unit(&self, value: f64, from: &Unit, to: &Unit) -> Result<f64, ConversionError> {
        if !from.is_compatible(to) {
            return Err(incompatible(from.canonical(), to.canonical()));
        }
        self.convert(value, from.canonical(), to.canonical())
    }

    /// Express `value`, a quantity in the unit written `from`, in the unit
    /// written `to`. Unit text is read as the unit parser reads it
    /// (everything after the first `/` is denominator); a symbol the parser
    /// does not know is its own dimension, so it converts only to itself.
    pub fn convert(&self, value: f64, from: &str, to: &str) -> Result<f64, ConversionError> {
        if from == to {
            return Ok(value);
        }
        let source = UnitTerms::split(from).terms;
        let target = UnitTerms::split(to).terms;
        if self.exponents(&source) != self.exponents(&target) {
            return Err(incompatible(from, to));
        }

        if let ([a], [b]) = (source.as_slice(), target.as_slice()) {
            if is_plain(a) && is_plain(b) {
                // The library lists some spellings one way only (`meters`
                // to `m`); the standard units reach those the other way.
                return self.plain(value, &a.symbol, &b.symbol).or_else(|error| {
                    self.via_standard(value, &source, &target)
                        .map_err(|_| error)
                });
            }
        }
        if self.same_shape(&source, &target) {
            let mut factor = 1.0;
            for (a, b) in source.iter().zip(&target) {
                let term = self.factor(&a.symbol, &b.symbol)?.powi(a.power);
                if a.in_denominator {
                    factor /= term;
                } else {
                    factor *= term;
                }
            }
            return Ok(value * factor);
        }
        self.via_standard(value, &source, &target)
    }

    /// `value` scaled by the two units' factors to the standard units.
    fn via_standard(
        &self,
        value: f64,
        source: &[UnitTerm],
        target: &[UnitTerm],
    ) -> Result<f64, ConversionError> {
        Ok(value * self.standard_factor(source)? / self.standard_factor(target)?)
    }

    /// The offset-free factor between two single symbols the library
    /// defines: how many `to` one `from` is. Exact when the library's path
    /// is made of exact fractions. `None` when there is no such factor
    /// (different dimensions, no path, or an offset such as `C` to `F`).
    pub fn ratio(&self, from: &str, to: &str) -> Option<Ratio> {
        if let Some(factor) = self.currency_factor(normalize(from), normalize(to)) {
            return Some(Ratio::Approximate(factor));
        }
        if let Some((numerator, denominator)) = self.library.get_conversion_ratio(from, to) {
            return Some(Ratio::Exact(numerator, denominator));
        }
        (self.library.convert(0.0, from, to) == Some(0.0))
            .then(|| self.library.convert(1.0, from, to))
            .flatten()
            .map(Ratio::Approximate)
    }

    /// A value in one plain symbol expressed in another, offsets included.
    fn plain(&self, value: f64, from: &str, to: &str) -> Result<f64, ConversionError> {
        let (from, to) = (normalize(from), normalize(to));
        if let Some(factor) = self.currency_factor(from, to) {
            return Ok(value * factor);
        }
        self.library
            .convert(value, from, to)
            .ok_or_else(|| self.missing(from, to))
    }

    /// How many `to` one `from` is (single symbols), offset included.
    fn factor(&self, from: &str, to: &str) -> Result<f64, ConversionError> {
        if from == to {
            return Ok(1.0);
        }
        self.plain(1.0, from, to)
    }

    /// Whether the two term lists pair up one to one: each pair in the same
    /// place, with the same exponent and the same dimension.
    fn same_shape(&self, source: &[UnitTerm], target: &[UnitTerm]) -> bool {
        source.len() == target.len()
            && source.iter().zip(target).all(|(a, b)| {
                a.in_denominator == b.in_denominator
                    && a.power == b.power
                    && a.is_one() == b.is_one()
                    && (a.is_one() || self.dimension(&a.symbol) == self.dimension(&b.symbol))
            })
    }

    /// How many standard units (`m`, `kg`, `s`, `USD`, `B`, ...) one of the
    /// unit is, symbol by symbol. A symbol with an offset to its standard
    /// unit (a temperature) has no such factor.
    fn standard_factor(&self, terms: &[UnitTerm]) -> Result<f64, ConversionError> {
        let mut numerator: BTreeMap<&str, i32> = BTreeMap::new();
        let mut denominator: BTreeMap<&str, i32> = BTreeMap::new();
        for term in terms.iter().filter(|term| !term.is_one()) {
            let side = if term.in_denominator {
                &mut denominator
            } else {
                &mut numerator
            };
            *side.entry(normalize(&term.symbol)).or_insert(0) += term.power;
        }

        let mut factor = 1.0;
        for (symbols, sign) in [(numerator, 1), (denominator, -1)] {
            for (symbol, power) in symbols {
                let base = self
                    .library
                    .get(symbol)
                    .and_then(|unit| unit.dimension().as_simple())
                    .ok_or_else(|| ConversionError::UnknownUnit(symbol.to_string()))?;
                let standard = super::algebra::standard_symbol(base);
                let zero = if symbol == standard {
                    0.0
                } else {
                    self.plain(0.0, symbol, &standard)?
                };
                if zero != 0.0 {
                    return Err(ConversionError::NoConversion {
                        from: symbol.to_string(),
                        to: standard,
                    });
                }
                factor *= self.factor(symbol, &standard)?.powi(sign * power);
            }
        }
        Ok(factor)
    }

    /// How many `to` one `from` is when both are currencies and the rate
    /// source has a rate for at least one of them; `None` leaves the
    /// conversion to the library. Rates are units per US dollar; a currency
    /// without one uses the library's rate from USD.
    fn currency_factor(&self, from: &str, to: &str) -> Option<f64> {
        if from == to {
            return None;
        }
        let (rate_from, rate_to) = (self.rates.units_per_usd(from), self.rates.units_per_usd(to));
        if rate_from.is_none() && rate_to.is_none() {
            return None;
        }
        let per_dollar = |code: &str, rate: Option<f64>| {
            rate.or_else(|| {
                (symbol_dimension(code, self.library) == Some(BaseDimension::Currency))
                    .then(|| self.library.convert(1.0, "USD", code))
                    .flatten()
            })
        };
        Some(per_dollar(to, rate_to)? / per_dollar(from, rate_from)?)
    }

    /// The dimension of one symbol: its known dimension, a currency when the
    /// rate source has a rate for it (`JPY`), or else a custom dimension
    /// named after it (as lenient parsing gives a symbol it does not know).
    fn dimension(&self, symbol: &str) -> BaseDimension {
        let code = normalize(symbol);
        symbol_dimension(code, self.library)
            .or_else(|| {
                self.rates
                    .units_per_usd(code)
                    .map(|_| BaseDimension::Currency)
            })
            .unwrap_or_else(|| BaseDimension::Custom(symbol.to_string()))
    }

    /// The dimension of a unit as a map from base dimension to net exponent
    /// (the normal form [`super::Dimension::exponents`] uses).
    fn exponents(&self, terms: &[UnitTerm]) -> BTreeMap<BaseDimension, i32> {
        let mut exponents = BTreeMap::new();
        for term in terms.iter().filter(|term| !term.is_one()) {
            let sign = if term.in_denominator { -1 } else { 1 };
            *exponents.entry(self.dimension(&term.symbol)).or_insert(0) += sign * term.power;
        }
        exponents.retain(|_, power| *power != 0);
        exponents
    }

    /// The error for two symbols of one dimension the library cannot convert.
    fn missing(&self, from: &str, to: &str) -> ConversionError {
        let currency = |symbol: &str| self.dimension(symbol) == BaseDimension::Currency;
        for symbol in [from, to] {
            if self.library.get(symbol).is_none() {
                return if currency(symbol) {
                    ConversionError::NoRate(symbol.to_string())
                } else {
                    ConversionError::UnknownUnit(symbol.to_string())
                };
            }
        }
        ConversionError::NoConversion {
            from: from.to_string(),
            to: to.to_string(),
        }
    }
}

fn incompatible(from: &str, to: &str) -> ConversionError {
    ConversionError::Incompatible {
        from: from.to_string(),
        to: to.to_string(),
    }
}

/// A term that is a bare symbol: no exponent, not after a `/`.
fn is_plain(term: &UnitTerm) -> bool {
    term.exponent.is_none() && !term.in_denominator
}

/// The library symbol for a currency sign (`$` is `USD`).
fn normalize(symbol: &str) -> &str {
    match symbol {
        "$" => "USD",
        "€" => "EUR",
        "£" => "GBP",
        other => other,
    }
}
