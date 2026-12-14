//! Text for a cell: what the grid shows and what an editor starts with,
//! and the unit choices the preferences offer.
//!
//! These rules used to live in the frontend (`src/lib/formatCell.ts` and the
//! preferences dialog). They are pure functions so the commands can send the
//! finished text and the frontend only renders it.
//!
//! # Display text ([`display_text`])
//!
//! - Empty cells show nothing, text shows as is, a boolean as `TRUE` or
//!   `FALSE`, an error as `#ERROR: <message>`.
//! - A number in `%` (stored as a fraction) shows times 100 with two
//!   decimals: `0.15` reads `15.00%`.
//! - A number in a currency ([`is_currency_unit`]) shows with thousands
//!   separators and two decimals, rounded half away from zero on its
//!   shortest decimal form: `1,234.50 USD`.
//! - Any other number shows as JavaScript writes it
//!   ([`script_number_text`]), followed by a space and the unit, if any.
//! - A number with a date or time format ([`NumberFormat`]) shows as ISO
//!   text: `2024-01-31`, `2024-01-31 14:30:00`, `14:30:00`. Serials follow
//!   Excel's 1900 calendar (serial 60 is `1900-02-29`, D26). A serial the
//!   format cannot show (negative, beyond 9999-12-31) shows as a number,
//!   and so does a value in a unit other than a day-based duration.
//!
//! # Edit text ([`edit_text`])
//!
//! The formula for a formula cell; a date or time as the same ISO text the
//! grid shows (which reads back as the same date); otherwise the stored
//! value with its
//! storage unit (`100 m`, never the display unit), a percentage as `7%`
//! (times 100, to 15 significant digits), text as is, a boolean as `TRUE`
//! or `FALSE` (which reads back as the same boolean), and nothing for an
//! empty cell or an error.

use crate::core::cell::{boolean_text, Cell, CellValue, NumberFormat};
use crate::core::conversion::format_unit;
use crate::core::formula::value::display_number;
use crate::core::settings::UnitPreferences;
use crate::core::units::{symbol_dimension, BaseDimension, Converter, UnitLibrary};
use crate::core::value_format::{format_serial, serial_in_days};
use serde::Serialize;

/// Currency signs that display conversion reads as currencies
/// (`$` is USD, `€` EUR, `£` GBP), whether or not the library lists them.
const CURRENCY_SIGNS: [&str; 3] = ["$", "€", "£"];

/// Whether a value in `unit` is money: a currency the unit library knows
/// (`USD`, `EUR`, `GBP`), a currency sign (`$`, `€`, `£`), or a currency the
/// workbook has a display rate for (`JPY`, `CAD`, `AUD` by default).
/// Compound units such as `USD/hr` are not money.
pub fn is_currency_unit(
    unit: &str,
    library: &UnitLibrary,
    preferences: Option<&UnitPreferences>,
) -> bool {
    CURRENCY_SIGNS.contains(&unit)
        || symbol_dimension(unit, library) == Some(BaseDimension::Currency)
        || preferences.is_some_and(|p| p.currency_rates.contains_key(unit))
}

/// A number shown as a date or a time: the ISO text of its serial, when
/// `format` is a date or time format, the number is a plain serial or a
/// day-based duration (converted to days), and the serial can be shown;
/// `None` otherwise (the number is shown as a number).
pub fn date_text(
    value: f64,
    unit: &str,
    format: NumberFormat,
    library: &UnitLibrary,
) -> Option<String> {
    if format.is_general() {
        return None;
    }
    let unit = if unit.is_empty() || unit == "1" {
        crate::core::units::Unit::dimensionless()
    } else {
        crate::core::units::parse_unit(unit, library).ok()?
    };
    format_serial(serial_in_days(value, &unit, library)?, format)
}

/// What the grid shows for a value in `unit` (internal notation such as
/// `m^2`; it is shown formatted, `m²`), under its number `format`. See the
/// module documentation.
pub fn display_text(
    value: &CellValue,
    unit: &str,
    format: NumberFormat,
    library: &UnitLibrary,
    preferences: Option<&UnitPreferences>,
) -> String {
    if let CellValue::Number(n) = value {
        if let Some(date) = date_text(*n, unit, format, library) {
            return date;
        }
    }
    match value {
        CellValue::Empty => String::new(),
        CellValue::Text(text) => text.clone(),
        CellValue::Boolean(b) => boolean_text(*b).to_string(),
        CellValue::Error(message) => format!("#ERROR: {}", message),
        CellValue::Number(n) => {
            if unit == "%" {
                return format!("{}%", fixed_two(n * 100.0));
            }
            let number = if is_currency_unit(unit, library, preferences) {
                money_text(*n)
            } else {
                script_number_text(*n)
            };
            with_unit(number, unit)
        }
    }
}

/// What an editor starts with for `cell`. See the module documentation.
pub fn edit_text(cell: &Cell) -> String {
    if let Some(formula) = cell.formula().filter(|f| !f.is_empty()) {
        return formula.to_string();
    }
    // A date reads back as the same date, in the same format.
    if let (CellValue::Number(n), true) = (cell.value(), cell.storage_unit().is_dimensionless()) {
        if let Some(date) = format_serial(*n, cell.format()) {
            return date;
        }
    }
    match cell.value() {
        CellValue::Text(text) => text.clone(),
        CellValue::Boolean(b) => boolean_text(*b).to_string(),
        CellValue::Number(n) => {
            let unit = cell.storage_unit().canonical();
            if unit == "%" {
                format!("{}%", display_number(n * 100.0))
            } else if unit.is_empty() {
                script_number_text(*n)
            } else {
                // The unit as stored (`ft^2`), not as displayed (`ft²`), so
                // committing the text unchanged gives back the same unit.
                format!("{} {}", script_number_text(*n), unit)
            }
        }
        CellValue::Empty | CellValue::Error(_) => String::new(),
    }
}

fn with_unit(number: String, unit: &str) -> String {
    let unit = format_unit(unit);
    if unit.is_empty() {
        number
    } else {
        format!("{} {}", number, unit)
    }
}

/// The shortest decimal digits of a finite, non-zero `|n|` and the position
/// of the decimal point: `n = 0.DIGITS × 10^point`.
fn shortest_digits(n: f64) -> (Vec<u8>, i32) {
    let scientific = format!("{:e}", n.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .unwrap_or((scientific.as_str(), "0"));
    let digits = mantissa
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    (digits, exponent.parse::<i32>().unwrap_or(0) + 1)
}

fn digit_text(digits: &[u8]) -> String {
    digits.iter().map(|d| char::from(b'0' + d)).collect()
}

fn zeros(count: i32) -> String {
    "0".repeat(count.max(0) as usize)
}

/// A number as JavaScript's `String(n)` writes it: the shortest digits that
/// read back as `n`, in plain notation from `1e-7` up to `1e21` and in
/// exponent notation (`1e+21`, `1.5e-7`) outside it. Binary noise is kept
/// (`0.30000000000000004`), as the grid has always shown it.
pub fn script_number_text(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }
    let (digits, point) = shortest_digits(n);
    let k = digits.len() as i32;
    let body = if k <= point && point <= 21 {
        format!("{}{}", digit_text(&digits), zeros(point - k))
    } else if 0 < point && point <= 21 {
        let (int, frac) = digits.split_at(point as usize);
        format!("{}.{}", digit_text(int), digit_text(frac))
    } else if -6 < point && point <= 0 {
        format!("0.{}{}", zeros(-point), digit_text(&digits))
    } else {
        let exponent = point - 1;
        let sign = if exponent < 0 { '-' } else { '+' };
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() {
            String::new()
        } else {
            format!(".{}", digit_text(rest))
        };
        format!("{}{}e{}{}", digit_text(first), rest, sign, exponent.abs())
    };
    if n < 0.0 {
        format!("-{}", body)
    } else {
        body
    }
}

/// Money: thousands separators and exactly two decimals (`1,234,567.89`,
/// `-5.00`), as `toLocaleString('en-US', { minimumFractionDigits: 2,
/// maximumFractionDigits: 2 })` writes it. Rounding is half away from zero
/// on the shortest decimal form, so `1.005` reads `1.01`.
pub fn money_text(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_infinite() {
        return format!("{}∞", sign);
    }

    // Integer and fraction digits of the shortest decimal form.
    let (mut int, mut frac) = if n == 0.0 {
        (vec![0], Vec::new())
    } else {
        let (digits, point) = shortest_digits(n);
        if point <= 0 {
            let mut frac = vec![0; (-point) as usize];
            frac.extend(digits);
            (vec![0], frac)
        } else if point as usize >= digits.len() {
            let mut int = digits;
            int.resize(point as usize, 0);
            (int, Vec::new())
        } else {
            let (int, frac) = digits.split_at(point as usize);
            (int.to_vec(), frac.to_vec())
        }
    };
    frac.resize(frac.len().max(3), 0);
    let round_up = frac[2] >= 5;
    frac.truncate(2);
    if round_up {
        increment(&mut int, &mut frac);
    }

    let int = digit_text(&int);
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{}{}.{}", sign, grouped, digit_text(&frac))
}

/// Add one in the last place of `int.frac`.
fn increment(int: &mut Vec<u8>, frac: &mut [u8]) {
    for digit in frac.iter_mut().rev().chain(int.iter_mut().rev()) {
        if *digit == 9 {
            *digit = 0;
        } else {
            *digit += 1;
            return;
        }
    }
    int.insert(0, 1);
}

/// `x.toFixed(2)` in JavaScript: the exact binary value rounded to two
/// decimals, a tie going away from zero; from `1e21` up, [`script_number_text`].
fn fixed_two(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.abs() >= 1e21 {
        return script_number_text(x);
    }
    let negative = x < 0.0;
    let a = x.abs();
    // Rust rounds an exact tie to even; JavaScript picks the larger value.
    // An exact tie at the third decimal is an odd multiple of 1/200 that is
    // also a multiple of 1/8 (so representable): 0.125, 0.375, 0.625, ...
    let scaled = a * 200.0;
    let tie = scaled.fract() == 0.0
        && scaled < 9.0e15
        && !(scaled as u64).is_multiple_of(2)
        && (scaled as u64).is_multiple_of(25)
        && scaled / 200.0 == a;
    let text = if tie {
        format!("{:.2}", (a * 100.0).ceil() / 100.0)
    } else {
        format!("{:.2}", a)
    };
    if negative {
        format!("-{}", text)
    } else {
        text
    }
}

/// A measurement system, for the unit choices of the Metric and Imperial
/// display modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitSystem {
    Metric,
    Imperial,
}

/// A unit the preferences can choose, with its label (`Meter (m)`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitOption {
    pub symbol: String,
    pub label: String,
    /// The system it belongs to; `None` for units both use (time, bytes).
    pub system: Option<UnitSystem>,
}

/// The units of one dimension (`Length`, `Mass`, `Time`, `Temperature`,
/// `Currency`, `DigitalStorage`, or a custom dimension such as tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitGroup {
    pub dimension: String,
    pub units: Vec<UnitOption>,
}

use UnitSystem::{Imperial, Metric};

/// Units with a label, in the order the preferences dialog has always
/// listed them.
const LABELLED_UNITS: &[(&str, &str, Option<UnitSystem>)] = &[
    ("mm", "Millimeter (mm)", Some(Metric)),
    ("cm", "Centimeter (cm)", Some(Metric)),
    ("m", "Meter (m)", Some(Metric)),
    ("km", "Kilometer (km)", Some(Metric)),
    ("in", "Inch (in)", Some(Imperial)),
    ("ft", "Foot (ft)", Some(Imperial)),
    ("yd", "Yard (yd)", Some(Imperial)),
    ("mi", "Mile (mi)", Some(Imperial)),
    ("mg", "Milligram (mg)", Some(Metric)),
    ("g", "Gram (g)", Some(Metric)),
    ("kg", "Kilogram (kg)", Some(Metric)),
    ("oz", "Ounce (oz)", Some(Imperial)),
    ("lb", "Pound (lb)", Some(Imperial)),
    ("s", "Second (s)", None),
    ("min", "Minute (min)", None),
    ("hr", "Hour (hr)", None),
    ("day", "Day (day)", None),
    ("month", "Month (month)", None),
    ("year", "Year (year)", None),
    ("quarter", "Quarter (quarter)", None),
    ("C", "Celsius (°C)", Some(Metric)),
    ("K", "Kelvin (K)", Some(Metric)),
    ("F", "Fahrenheit (°F)", Some(Imperial)),
    ("USD", "US Dollar (USD)", None),
    ("EUR", "Euro (EUR)", None),
    ("GBP", "British Pound (GBP)", None),
    ("B", "Byte (B)", None),
    ("KB", "Kilobyte (KB)", None),
    ("MB", "Megabyte (MB)", None),
    ("GB", "Gigabyte (GB)", None),
    ("TB", "Terabyte (TB)", None),
    ("PB", "Petabyte (PB)", None),
    ("b", "Bit (b)", None),
    ("Kb", "Kilobit (Kb)", None),
    ("Mb", "Megabit (Mb)", None),
    ("Gb", "Gigabit (Gb)", None),
    ("Tb", "Terabit (Tb)", None),
    ("Pb", "Petabit (Pb)", None),
    ("Tok", "Token (Tok)", None),
    ("MTok", "Million tokens (MTok)", None),
];

/// The order dimensions are listed in; others follow alphabetically.
const DIMENSION_ORDER: [&str; 6] = [
    "Length",
    "Mass",
    "Time",
    "Temperature",
    "Currency",
    "DigitalStorage",
];

fn dimension_name(dimension: &BaseDimension) -> String {
    match dimension {
        BaseDimension::Length => "Length".to_string(),
        BaseDimension::Mass => "Mass".to_string(),
        BaseDimension::Time => "Time".to_string(),
        BaseDimension::Temperature => "Temperature".to_string(),
        BaseDimension::Currency => "Currency".to_string(),
        BaseDimension::DigitalStorage => "DigitalStorage".to_string(),
        BaseDimension::Custom(name) => name.clone(),
    }
}

/// Whether `symbol` is another spelling of `other` (`meters` of `m`, `h` of
/// `hr`): one converts to the other one to one, with no offset.
fn is_spelling_of(symbol: &str, other: &str, library: &UnitLibrary) -> bool {
    let converter = Converter::new(library);
    symbol != other
        && converter.convert(1.0, symbol, other) == Ok(1.0)
        && converter.convert(0.0, symbol, other) == Ok(0.0)
}

/// Every unit of the library, grouped by dimension, for the preferences:
/// labelled units first in the order the dialog has always shown them, then
/// the rest alphabetically (labelled with their symbol). Other spellings of
/// a labelled unit (`meters`, `h`, `Celsius`) are left out.
pub fn unit_groups(library: &UnitLibrary) -> Vec<UnitGroup> {
    let mut groups: Vec<UnitGroup> = Vec::new();
    let mut add = |dimension: String, option: UnitOption| match groups
        .iter_mut()
        .find(|g| g.dimension == dimension)
    {
        Some(group) => group.units.push(option),
        None => groups.push(UnitGroup {
            dimension,
            units: vec![option],
        }),
    };

    for (symbol, label, system) in LABELLED_UNITS {
        if let Some(dimension) = symbol_dimension(symbol, library) {
            add(
                dimension_name(&dimension),
                UnitOption {
                    symbol: symbol.to_string(),
                    label: label.to_string(),
                    system: *system,
                },
            );
        }
    }

    // `symbols()` is sorted, so the rest arrive alphabetically.
    for symbol in library.symbols() {
        let labelled = LABELLED_UNITS.iter().any(|(s, _, _)| *s == symbol);
        let spelling = LABELLED_UNITS
            .iter()
            .any(|(other, _, _)| is_spelling_of(symbol, other, library));
        if labelled || spelling {
            continue;
        }
        if let Some(dimension) = symbol_dimension(symbol, library) {
            add(
                dimension_name(&dimension),
                UnitOption {
                    symbol: symbol.to_string(),
                    label: symbol.to_string(),
                    system: None,
                },
            );
        }
    }

    let rank = |name: &str| {
        DIMENSION_ORDER
            .iter()
            .position(|d| *d == name)
            .unwrap_or(DIMENSION_ORDER.len())
    };
    groups.sort_by(|a, b| {
        rank(&a.dimension)
            .cmp(&rank(&b.dimension))
            .then_with(|| a.dimension.cmp(&b.dimension))
    });
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::units::Unit;

    fn library() -> UnitLibrary {
        UnitLibrary::new()
    }

    /// What the grid shows for a number in a unit (no workbook rates).
    fn shown(value: f64, unit: &str) -> String {
        display_text(
            &CellValue::Number(value),
            unit,
            NumberFormat::General,
            &library(),
            None,
        )
    }

    fn number_cell(value: f64, unit: &str) -> Cell {
        let unit = if unit.is_empty() {
            Unit::dimensionless()
        } else if unit == "%" {
            Unit::simple("%", BaseDimension::Custom("%".to_string()))
        } else {
            crate::core::units::parse_unit_lenient(unit, &library())
        };
        Cell::new(value, unit)
    }

    // These mirror `src/lib/formatCell.test.ts` case by case, as it stood
    // when the rules moved here.

    #[test]
    fn shows_empty_cells_as_nothing() {
        assert_eq!(
            display_text(
                &CellValue::Empty,
                "",
                NumberFormat::General,
                &library(),
                None
            ),
            ""
        );
    }

    #[test]
    fn shows_text_as_is() {
        let text = CellValue::Text("Revenue".to_string());
        assert_eq!(
            display_text(&text, "", NumberFormat::General, &library(), None),
            "Revenue"
        );
    }

    #[test]
    fn prefixes_errors_with_error() {
        let error = CellValue::Error("Division by zero".to_string());
        assert_eq!(
            display_text(&error, "", NumberFormat::General, &library(), None),
            "#ERROR: Division by zero"
        );
    }

    #[test]
    fn shows_a_plain_number_without_a_unit() {
        assert_eq!(shown(42.0, ""), "42");
        assert_eq!(shown(0.1 + 0.2, ""), "0.30000000000000004");
        assert_eq!(shown(1e21, ""), "1e+21");
    }

    #[test]
    fn appends_the_unit() {
        assert_eq!(shown(100.0, "m"), "100 m");
        assert_eq!(shown(72000.0, "USD/month"), "72000 USD/month");
        // The display unit, when the caller passes it: 1 m shown in feet.
        assert_eq!(shown(3.28084, "ft"), "3.28084 ft");
    }

    #[test]
    fn formats_currencies_with_separators_and_two_decimals() {
        assert_eq!(shown(1234.5, "USD"), "1,234.50 USD");
        assert_eq!(shown(1234567.891, "EUR"), "1,234,567.89 EUR");
        assert_eq!(shown(-5.0, "GBP"), "-5.00 GBP");
        assert_eq!(shown(10.0, "$"), "10.00 $");
        assert_eq!(shown(10.0, "€"), "10.00 €");
        assert_eq!(shown(10.0, "£"), "10.00 £");
    }

    #[test]
    fn the_unit_shown_decides_whether_a_value_is_money() {
        // A value converted to USD for display is money.
        assert_eq!(shown(1000.0, "USD"), "1,000.00 USD");
        // Fixed: every currency the workbook knows is money, not only six
        // hard-coded ones (JPY has a display rate by default).
        let preferences = UnitPreferences::default();
        assert_eq!(
            display_text(
                &CellValue::Number(1000.0),
                "JPY",
                NumberFormat::General,
                &library(),
                Some(&preferences)
            ),
            "1,000.00 JPY"
        );
        assert!(is_currency_unit("CAD", &library(), Some(&preferences)));
        assert!(!is_currency_unit("JPY", &library(), None));
        assert!(!is_currency_unit("m", &library(), Some(&preferences)));
    }

    #[test]
    fn does_not_treat_compound_money_units_as_currency() {
        assert_eq!(shown(1234.5, "USD/hr"), "1234.5 USD/hr");
    }

    #[test]
    fn shows_percentages_as_fractions_times_100_with_two_decimals() {
        assert_eq!(shown(0.15, "%"), "15.00%");
        assert_eq!(shown(0.125, "%"), "12.50%");
        assert_eq!(shown(1.0, "%"), "100.00%");
    }

    #[test]
    fn formats_a_cell_with_a_warning_like_any_other() {
        // The warning travels separately; the text is the value's.
        assert_eq!(shown(15.0, "m"), "15 m");
    }

    #[test]
    fn shows_units_formatted() {
        assert_eq!(shown(2.0, "ft^2"), "2 ft²");
        assert_eq!(shown(2.0, "kg*m"), "2 kg·m");
    }

    #[test]
    fn edit_text_is_empty_for_an_empty_cell() {
        assert_eq!(edit_text(&Cell::empty()), "");
    }

    #[test]
    fn edit_text_prefers_the_formula() {
        let mut cell = Cell::with_formula("=A1 + A2");
        cell.set_value(CellValue::Number(300.0));
        assert_eq!(edit_text(&cell), "=A1 + A2");
    }

    #[test]
    fn edit_text_gives_text_as_is() {
        assert_eq!(edit_text(&Cell::with_text("abc")), "abc");
    }

    #[test]
    fn edit_text_gives_the_number_with_its_storage_unit() {
        let mut cell = number_cell(100.0, "m");
        cell.set_display_unit(Some(Unit::simple("ft", BaseDimension::Length)));
        assert_eq!(edit_text(&cell), "100 m");
        assert_eq!(edit_text(&number_cell(1234.5, "USD")), "1234.5 USD");
        assert_eq!(edit_text(&number_cell(7.0, "")), "7");
    }

    #[test]
    fn edit_text_round_trips_units_with_exponents() {
        // The editor shows the unit as stored, so committing the text
        // unchanged gives back the same cell: `ft²` would not parse as ft^2.
        let library = crate::core::units::UnitLibrary::new();
        for unit in ["ft^2", "kg*m/s^2", "USD/GB/month", "1/ft^2", "mi/hr"] {
            let cell = number_cell(3.0, unit);
            let text = edit_text(&cell);
            assert_eq!(text, format!("3 {unit}"));
            let reparsed = crate::core::cell_input::parse_cell_entry(&text, &library).into_cell();
            assert_eq!(reparsed.as_number(), Some(3.0), "{unit}");
            assert_eq!(
                reparsed.storage_unit().dimension().exponents(),
                cell.storage_unit().dimension().exponents(),
                "{unit}"
            );
        }
    }

    #[test]
    fn edit_text_gives_percentages_times_100_without_binary_noise() {
        assert_eq!(edit_text(&number_cell(0.15, "%")), "15%");
        // Fixed: was `7.000000000000001%`.
        assert_eq!(edit_text(&number_cell(0.07, "%")), "7%");
    }

    #[test]
    fn edit_text_is_empty_for_an_error_without_a_formula() {
        let mut cell = Cell::empty();
        cell.set_value(CellValue::Error("x".to_string()));
        assert_eq!(edit_text(&cell), "");
    }

    #[test]
    fn script_number_text_matches_javascript() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-42.5, "-42.5"),
            (123456789012345680000.0, "123456789012345680000"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (0.000001, "0.000001"),
            (1e-7, "1e-7"),
            (-1.5e-7, "-1.5e-7"),
            (3.28084, "3.28084"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (n, expected) in cases {
            assert_eq!(script_number_text(n), expected, "{n}");
        }
    }

    #[test]
    fn money_text_matches_en_us_locale_formatting() {
        // Expected values are what Node's Intl gives.
        let cases = [
            (1.005, "1.01"),
            (0.125, "0.13"),
            (2.675, "2.68"),
            (0.005, "0.01"),
            (-0.001, "-0.00"),
            (-0.0, "-0.00"),
            (0.0, "0.00"),
            (999.995, "1,000.00"),
            (1e21, "1,000,000,000,000,000,000,000.00"),
            (1.2345e25, "12,345,000,000,000,000,000,000,000.00"),
            (1e-7, "0.00"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "∞"),
            (f64::NEG_INFINITY, "-∞"),
        ];
        for (n, expected) in cases {
            assert_eq!(money_text(n), expected, "{n}");
        }
    }

    #[test]
    fn percentages_round_like_to_fixed() {
        // (x * 100).toFixed(2) in JavaScript.
        let cases = [
            (0.00125, "0.13"),
            (-0.00125, "-0.13"),
            (0.0012, "0.12"),
            (1.005, "100.50"),
            (-0.00001, "-0.00"),
            (1e20, "1e+22"),
        ];
        for (fraction, expected) in cases {
            assert_eq!(fixed_two(fraction * 100.0), expected, "{fraction}");
        }
    }

    #[test]
    fn unit_groups_keep_the_dialog_order_then_the_rest() {
        let groups = unit_groups(&library());
        let names: Vec<&str> = groups.iter().map(|g| g.dimension.as_str()).collect();
        assert_eq!(
            &names[..6],
            [
                "Length",
                "Mass",
                "Time",
                "Temperature",
                "Currency",
                "DigitalStorage"
            ]
        );
        let symbols = |dimension: &str| -> Vec<String> {
            groups
                .iter()
                .find(|g| g.dimension == dimension)
                .unwrap()
                .units
                .iter()
                .map(|u| u.symbol.clone())
                .collect()
        };
        let starts_with = |dimension: &str, expected: &[&str]| {
            let actual = symbols(dimension);
            assert_eq!(&actual[..expected.len()], expected, "{dimension}");
        };
        // Everything the dialog offered, in its order.
        starts_with("Length", &["mm", "cm", "m", "km", "in", "ft", "yd", "mi"]);
        starts_with("Mass", &["mg", "g", "kg", "oz", "lb"]);
        starts_with("Time", &["s", "min", "hr", "day", "month", "year"]);
        starts_with("Temperature", &["C", "K", "F"]);
        starts_with("DigitalStorage", &["B", "KB", "MB", "GB", "TB", "PB"]);

        // Other spellings are not offered.
        for spelling in ["meters", "feet", "h", "yr", "Celsius", "kelvin", "pounds"] {
            assert!(
                groups
                    .iter()
                    .all(|g| g.units.iter().all(|u| u.symbol != spelling)),
                "{spelling}"
            );
        }

        let length = &groups[0].units;
        assert_eq!(length[2].label, "Meter (m)");
        assert_eq!(length[2].system, Some(UnitSystem::Metric));
        assert_eq!(length[5].system, Some(UnitSystem::Imperial));
    }

    #[test]
    fn unit_groups_cover_every_unit_of_the_library() {
        let library = library();
        let groups = unit_groups(&library);
        let listed: Vec<&str> = groups
            .iter()
            .flat_map(|g| g.units.iter().map(|u| u.symbol.as_str()))
            .collect();
        for symbol in library.symbols() {
            let covered = listed.contains(&symbol)
                || listed
                    .iter()
                    .any(|other| is_spelling_of(symbol, other, &library));
            assert!(covered, "{symbol} is neither listed nor a spelling");
        }
        // No symbol is listed twice.
        let mut sorted = listed.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), listed.len());
    }
}
