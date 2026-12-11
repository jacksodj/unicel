//! The one unit parser.
//!
//! Every place that turns unit text into a [`Unit`] goes through here: unit
//! literals in formulas, `CONVERT`, the MCP tools and values typed into a
//! cell. The syntax is:
//!
//! ```text
//! unit     = term { ("*" | "/") term }
//! term     = symbol [ "^" integer ]
//! ```
//!
//! Everything after the first `/` is in the denominator, so `USD/GB/month`
//! is `USD / (GB * month)` and `$/GB*hr` is `$ / (GB * hr)` (the same reading
//! as [`super::algebra::extract_unit_symbols`]). A term `1` is a placeholder
//! (`1/ft^2`). Whitespace around operators is ignored.
//!
//! Two modes decide what happens to a symbol the parser does not know:
//! [`ParseMode::Strict`] (formulas, MCP) rejects it, [`ParseMode::Lenient`]
//! (cell input) keeps it as a custom unit named after itself, so a user can
//! type `5 apples`.

use super::{BaseDimension, Unit, UnitLibrary};
use std::result::Result;

#[derive(Debug, PartialEq)]
pub enum ParseError {
    UnknownUnit(String),
    InvalidFormat(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::UnknownUnit(unit) => write!(f, "Unknown unit: {}", unit),
            ParseError::InvalidFormat(msg) => write!(f, "Invalid format: {}", msg),
        }
    }
}

impl std::error::Error for ParseError {}

/// What the parser does with a symbol it cannot resolve to a dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseMode {
    /// Unknown symbols and malformed terms are errors. Used inside formulas
    /// and by the MCP tools, where a typo must not silently become a unit.
    Strict,
    /// Unknown symbols become custom units (`BaseDimension::Custom`) named
    /// after themselves. Used for values typed into a cell (`5 apples`).
    Lenient,
}

/// The operator written before a term.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermOp {
    /// The first term of the unit.
    First,
    /// Written after `*`.
    Times,
    /// Written after `/`.
    Per,
}

/// One `symbol[^power]` piece of a unit, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitTerm {
    /// The operator written before this term.
    pub op: TermOp,
    /// The unit symbol (`ft`, `$`, `1`), trimmed.
    pub symbol: String,
    /// The exponent as written after `^`, if any (`"2"`, `"-1"`).
    pub exponent: Option<String>,
    /// The exponent as a number (1 when none was written).
    pub power: i32,
    /// Whether the term comes after the first `/`.
    pub in_denominator: bool,
}

impl UnitTerm {
    /// Whether the term is the placeholder `1` (as in `1/ft^2`).
    pub fn is_one(&self) -> bool {
        self.symbol == "1" && self.exponent.is_none()
    }
}

/// A unit split into its terms, in the order written.
///
/// This is purely syntactic: it does not look symbols up. A term whose
/// exponent is not an integer (`ft^x`) is kept whole as a symbol with power
/// 1, which [`ParseMode::Strict`] then reports as unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitTerms {
    pub terms: Vec<UnitTerm>,
}

impl UnitTerms {
    /// Split unit text into terms.
    pub fn split(text: &str) -> Self {
        let text = text.trim();
        let mut terms = Vec::new();
        if text.is_empty() {
            return Self { terms };
        }

        let mut op = TermOp::First;
        let mut in_denominator = false;
        let mut start = 0;
        for (index, ch) in text.char_indices() {
            if ch == '*' || ch == '/' {
                terms.push(Self::term(&text[start..index], op, in_denominator));
                if ch == '/' {
                    in_denominator = true;
                    op = TermOp::Per;
                } else {
                    op = TermOp::Times;
                }
                start = index + ch.len_utf8();
            }
        }
        terms.push(Self::term(&text[start..], op, in_denominator));
        Self { terms }
    }

    fn term(piece: &str, op: TermOp, in_denominator: bool) -> UnitTerm {
        let piece = piece.trim();
        if let Some((symbol, exponent)) = piece.split_once('^') {
            let exponent = exponent.trim();
            if let Ok(power) = exponent.parse::<i32>() {
                return UnitTerm {
                    op,
                    symbol: symbol.trim().to_string(),
                    exponent: Some(exponent.to_string()),
                    power,
                    in_denominator,
                };
            }
        }
        UnitTerm {
            op,
            symbol: piece.to_string(),
            exponent: None,
            power: 1,
            in_denominator,
        }
    }

    /// Whether the text has more than one term or an exponent, i.e. is not a
    /// plain symbol such as `m` or `apples per day`.
    pub fn is_compound(&self) -> bool {
        self.terms.len() > 1 || self.terms.iter().any(|term| term.exponent.is_some())
    }

    /// Write the terms back as text, with no whitespace around operators.
    pub fn to_text(&self) -> String {
        self.to_text_with(|term| term.symbol.clone())
    }

    /// Write the terms back as text, replacing each symbol with `symbol(term)`.
    /// Operators and exponents are kept as written.
    pub fn to_text_with(&self, mut symbol: impl FnMut(&UnitTerm) -> String) -> String {
        let mut text = String::new();
        for term in &self.terms {
            match term.op {
                TermOp::First => {}
                TermOp::Times => text.push('*'),
                TermOp::Per => text.push('/'),
            }
            text.push_str(&symbol(term));
            if let Some(exponent) = &term.exponent {
                text.push('^');
                text.push_str(exponent);
            }
        }
        text
    }
}

/// Parse unit text into a [`Unit`], rejecting unknown symbols.
///
/// Accepts simple symbols (`m`, `$`), exponents (`m^2`, `ft^-1`), and products
/// and quotients of any length (`kg*m/s^2`, `USD/GB/month`, `1/ft^2`). Empty
/// text is dimensionless. See the module documentation for the syntax.
pub fn parse_unit(symbol: &str, library: &UnitLibrary) -> Result<Unit, ParseError> {
    parse_unit_with_mode(symbol, library, ParseMode::Strict)
}

/// Parse unit text typed by a user, keeping unknown symbols as custom units.
///
/// Never fails: `apples` becomes a custom unit `apples`, and `apples/day` a
/// custom dimension over time.
pub fn parse_unit_lenient(symbol: &str, library: &UnitLibrary) -> Unit {
    match parse_unit_with_mode(symbol, library, ParseMode::Lenient) {
        Ok(unit) => unit,
        // Lenient parsing has no failure path; keep the text as a custom unit
        // rather than panic if that ever changes.
        Err(_) => {
            let text = symbol.trim();
            Unit::simple(text, BaseDimension::Custom(text.to_string()))
        }
    }
}

/// Parse unit text in the given mode. See [`parse_unit`] and
/// [`parse_unit_lenient`].
pub fn parse_unit_with_mode(
    symbol: &str,
    library: &UnitLibrary,
    mode: ParseMode,
) -> Result<Unit, ParseError> {
    let symbol = symbol.trim();

    // A symbol the library knows is returned as the library defines it.
    if let Some(unit) = library.get(symbol) {
        return Ok(unit.clone());
    }

    if symbol.is_empty() {
        return Ok(Unit::dimensionless());
    }

    let split = UnitTerms::split(symbol);
    if !split.is_compound() {
        let base = resolve(symbol, library, mode)?;
        return Ok(Unit::simple(symbol, base));
    }

    let mut numerator = Vec::new();
    let mut denominator = Vec::new();
    for term in &split.terms {
        if term.is_one() {
            continue;
        }
        if term.symbol.is_empty() && mode == ParseMode::Strict {
            return Err(ParseError::InvalidFormat(format!(
                "missing unit symbol in '{}'",
                symbol
            )));
        }
        let base = resolve(&term.symbol, library, mode)?;
        if term.in_denominator {
            denominator.push((base, term.power));
        } else {
            numerator.push((base, term.power));
        }
    }

    Ok(Unit::compound(split.to_text(), numerator, denominator))
}

/// The base dimension of a single unit symbol (`ft`, `$`, `hours`), if known.
///
/// Looks in the library first, then in the built-in names the library does
/// not define (long forms such as `kilometers`, currency `$`, bit and token
/// names). This is the one table of symbol dimensions outside the library.
pub fn symbol_dimension(symbol: &str, library: &UnitLibrary) -> Option<BaseDimension> {
    if let Some(base) = library
        .get(symbol)
        .and_then(|unit| unit.dimension().as_simple())
    {
        return Some(base.clone());
    }
    builtin_dimension(symbol)
}

fn resolve(
    symbol: &str,
    library: &UnitLibrary,
    mode: ParseMode,
) -> Result<BaseDimension, ParseError> {
    match symbol_dimension(symbol, library) {
        Some(base) => Ok(base),
        None => match mode {
            ParseMode::Strict => Err(ParseError::UnknownUnit(symbol.to_string())),
            ParseMode::Lenient => Ok(BaseDimension::Custom(symbol.to_string())),
        },
    }
}

/// Symbols with a known dimension that are not (all) in the library.
fn builtin_dimension(symbol: &str) -> Option<BaseDimension> {
    let base = match symbol {
        // Length
        "m" | "cm" | "mm" | "km" | "in" | "ft" | "yd" | "mi" | "meter" | "meters"
        | "centimeter" | "centimeters" | "millimeter" | "millimeters" | "kilometer"
        | "kilometers" | "inch" | "inches" | "foot" | "feet" | "yard" | "yards" | "mile"
        | "miles" => BaseDimension::Length,

        // Mass
        "g" | "kg" | "mg" | "oz" | "lb" | "gram" | "grams" | "kilogram" | "kilograms"
        | "milligram" | "milligrams" | "ounce" | "ounces" | "pound" | "pounds" => {
            BaseDimension::Mass
        }

        // Time, including the period units used in rates ($/quarter, $/year)
        "s" | "min" | "hr" | "h" | "second" | "seconds" | "minute" | "minutes" | "hour"
        | "hours" | "day" | "days" | "month" | "months" | "quarter" | "quarters" | "year"
        | "years" | "yr" => BaseDimension::Time,

        // Temperature
        "C" | "F" | "K" | "Celsius" | "celsius" | "Fahrenheit" | "fahrenheit" | "Kelvin"
        | "kelvin" => BaseDimension::Temperature,

        // Currency
        "USD" | "EUR" | "GBP" | "$" => BaseDimension::Currency,

        // Token counts are their own dimension: they do not convert to bytes.
        "Tok" | "tok" | "KTok" | "Ktok" | "MTok" | "Mtok" => BaseDimension::tokens(),

        // Digital storage: bytes and bits
        "B" | "b" | "KB" | "Kb" | "MB" | "Mb" | "GB" | "Gb" | "TB" | "Tb" | "PB" | "Pb"
        | "byte" | "bytes" | "kilobyte" | "kilobytes" | "megabyte" | "megabytes" | "gigabyte"
        | "gigabytes" | "terabyte" | "terabytes" | "petabyte" | "petabytes" | "bits" | "Kbits"
        | "Mbits" | "Gbits" | "Tbits" => BaseDimension::DigitalStorage,

        _ => return None,
    };
    Some(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn exponents(unit: &Unit) -> BTreeMap<BaseDimension, i32> {
        unit.dimension().exponents()
    }

    #[test]
    fn test_parse_known_units() {
        let library = UnitLibrary::new();

        // Parse length units
        let meters = parse_unit("m", &library).unwrap();
        assert_eq!(meters.original(), "m");

        let feet = parse_unit("ft", &library).unwrap();
        assert_eq!(feet.original(), "ft");

        // Parse mass units
        let kg = parse_unit("kg", &library).unwrap();
        assert_eq!(kg.original(), "kg");

        // Parse time units
        let seconds = parse_unit("s", &library).unwrap();
        assert_eq!(seconds.original(), "s");
    }

    #[test]
    fn test_parse_unknown_unit() {
        let library = UnitLibrary::new();

        let result = parse_unit("xyz", &library);
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err(),
            ParseError::UnknownUnit("xyz".to_string())
        );
    }

    #[test]
    fn test_parse_empty_unit() {
        let library = UnitLibrary::new();

        let result = parse_unit("", &library).unwrap();
        assert!(result.is_dimensionless());
    }

    #[test]
    fn test_parse_with_whitespace() {
        let library = UnitLibrary::new();

        let result = parse_unit("  m  ", &library).unwrap();
        assert_eq!(result.original(), "m");
    }

    #[test]
    fn simple_quotient_and_product_keep_their_shape() {
        let library = UnitLibrary::new();
        let rate = parse_unit("$/ft", &library).unwrap();
        assert_eq!(rate.canonical(), "$/ft");
        assert_eq!(
            rate,
            Unit::compound(
                "$/ft",
                vec![(BaseDimension::Currency, 1)],
                vec![(BaseDimension::Length, 1)]
            )
        );
        let area = parse_unit("ft*ft", &library).unwrap();
        assert_eq!(
            area,
            Unit::compound(
                "ft*ft",
                vec![(BaseDimension::Length, 1), (BaseDimension::Length, 1)],
                vec![]
            )
        );
    }

    #[test]
    fn exponents_are_parsed() {
        let library = UnitLibrary::new();
        let area = parse_unit("m^2", &library).unwrap();
        assert_eq!(area.canonical(), "m^2");
        assert_eq!(
            area,
            Unit::compound("m^2", vec![(BaseDimension::Length, 2)], vec![])
        );

        let per_foot = parse_unit("ft^-1", &library).unwrap();
        assert_eq!(
            exponents(&per_foot),
            BTreeMap::from([(BaseDimension::Length, -1)])
        );
    }

    #[test]
    fn multi_term_units_are_parsed() {
        let library = UnitLibrary::new();
        let force = parse_unit("kg*m/s^2", &library).unwrap();
        assert_eq!(force.canonical(), "kg*m/s^2");
        assert_eq!(
            exponents(&force),
            BTreeMap::from([
                (BaseDimension::Length, 1),
                (BaseDimension::Mass, 1),
                (BaseDimension::Time, -2)
            ])
        );

        // Everything after the first `/` is in the denominator.
        let price = parse_unit("USD/GB/month", &library).unwrap();
        assert_eq!(
            exponents(&price),
            BTreeMap::from([
                (BaseDimension::Currency, 1),
                (BaseDimension::DigitalStorage, -1),
                (BaseDimension::Time, -1)
            ])
        );
        let same = parse_unit("$/GB*hr", &library).unwrap();
        assert_eq!(exponents(&same), exponents(&price));
    }

    #[test]
    fn leading_one_is_a_placeholder() {
        let library = UnitLibrary::new();
        let per_area = parse_unit("1/ft^2", &library).unwrap();
        assert_eq!(per_area.canonical(), "1/ft^2");
        assert_eq!(
            per_area,
            Unit::compound("1/ft^2", vec![], vec![(BaseDimension::Length, 2)])
        );
    }

    #[test]
    fn whitespace_around_operators_is_ignored() {
        let library = UnitLibrary::new();
        let rate = parse_unit(" $ / ft ^ 2 ", &library).unwrap();
        assert_eq!(rate.canonical(), "$/ft^2");
        assert_eq!(
            exponents(&rate),
            BTreeMap::from([(BaseDimension::Currency, 1), (BaseDimension::Length, -2)])
        );
    }

    #[test]
    fn strict_mode_rejects_unknown_and_malformed_terms() {
        let library = UnitLibrary::new();
        assert_eq!(
            parse_unit("apples/day", &library),
            Err(ParseError::UnknownUnit("apples".to_string()))
        );
        assert_eq!(
            parse_unit("ft^x", &library),
            Err(ParseError::UnknownUnit("ft^x".to_string()))
        );
        assert!(matches!(
            parse_unit("m/", &library),
            Err(ParseError::InvalidFormat(_))
        ));
        assert!(parse_unit("€", &library).is_err());
    }

    #[test]
    fn lenient_mode_keeps_unknown_symbols_as_custom_units() {
        let library = UnitLibrary::new();
        let apples = parse_unit_lenient("apples", &library);
        assert_eq!(
            apples,
            Unit::simple("apples", BaseDimension::Custom("apples".to_string()))
        );

        let per_day = parse_unit_lenient("apples/day", &library);
        assert_eq!(
            per_day,
            Unit::compound(
                "apples/day",
                vec![(BaseDimension::Custom("apples".to_string()), 1)],
                vec![(BaseDimension::Time, 1)]
            )
        );

        // A non-integer exponent keeps the whole text as one custom symbol.
        let odd = parse_unit_lenient("ft^x", &library);
        assert_eq!(
            odd,
            Unit::simple("ft^x", BaseDimension::Custom("ft^x".to_string()))
        );

        // Text with spaces but no operator is one custom unit.
        let phrase = parse_unit_lenient("apples per day", &library);
        assert_eq!(phrase.canonical(), "apples per day");
    }

    #[test]
    fn both_modes_agree_on_known_units() {
        let library = UnitLibrary::new();
        for text in [
            "m",
            "kilometers",
            "Celsius",
            "hours",
            "$",
            "b",
            "bits",
            "tok",
            "m^2",
            "kg*m/s^2",
            "USD/GB/month",
            "1/ft^2",
            "mi/hr^2",
        ] {
            assert_eq!(
                parse_unit(text, &library).unwrap(),
                parse_unit_lenient(text, &library),
                "modes disagree on {}",
                text
            );
        }
    }

    #[test]
    fn long_names_bits_and_tokens_have_dimensions() {
        let library = UnitLibrary::new();
        for (text, base) in [
            ("kilometers", BaseDimension::Length),
            ("Fahrenheit", BaseDimension::Temperature),
            ("gigabytes", BaseDimension::DigitalStorage),
            ("b", BaseDimension::DigitalStorage),
            ("Kbits", BaseDimension::DigitalStorage),
            ("tok", BaseDimension::tokens()),
        ] {
            assert_eq!(symbol_dimension(text, &library), Some(base.clone()));
            assert_eq!(
                parse_unit(text, &library).unwrap(),
                Unit::simple(text, base)
            );
        }
        assert_eq!(symbol_dimension("€", &library), None);
        assert_eq!(symbol_dimension("%", &library), None);
    }

    #[test]
    fn terms_round_trip_with_their_operators() {
        for text in ["USD/GB/month", "kg*m/s^2", "1/ft^2", "ft^2*s", "m"] {
            assert_eq!(UnitTerms::split(text).to_text(), text);
        }
        let terms = UnitTerms::split("$/GB*hr");
        let denominators: Vec<bool> = terms.terms.iter().map(|t| t.in_denominator).collect();
        assert_eq!(denominators, vec![false, true, true]);
    }
}
