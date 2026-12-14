//! Parsing what the user typed into a cell.
//!
//! Two steps, both pure:
//!
//! 1. [`parse_cell_input`] splits off an inline label definition:
//!    `label: value` names the cell and gives it a literal value
//!    (`tax_rate: 0.15`), `label:= formula` names it and gives it a formula
//!    (`total:= A1+A2`).
//! 2. [`parse_cell_entry`] decides what the remaining text is: empty, a
//!    formula, a number with an optional unit, a percentage, a currency
//!    amount, or text.

use crate::core::cell::Cell;
use crate::core::units::{parse_unit_lenient, BaseDimension, Unit, UnitLibrary};
use crate::core::value_format::{parse_date_input, NumberFormat};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CellInputError {
    #[error("Invalid label name: {0}")]
    InvalidLabelName(String),

    #[error("Parse error: {0}")]
    ParseError(String),
}

/// Result of parsing cell input
#[derive(Debug, Clone, PartialEq)]
pub enum CellInput {
    /// Plain value or formula (no label)
    Plain(String),

    /// Labeled value: name and the value/formula
    Labeled {
        label: String,
        content: String,
        is_formula: bool,
    },
}

/// Parse cell input to detect inline label definitions
///
/// Examples:
/// - "100" -> Plain("100")
/// - "=A1+A2" -> Plain("=A1+A2")
/// - "tax_rate: 0.15" -> Labeled { label: "tax_rate", content: "0.15", is_formula: false }
/// - "total:= A1+A2" -> Labeled { label: "total", content: "=A1+A2", is_formula: true }
pub fn parse_cell_input(input: &str) -> Result<CellInput, CellInputError> {
    let input = input.trim();

    // Check for label syntax: "label: value" or "label:= formula"
    if let Some((label_part, content_part)) = split_label(input) {
        let label = label_part.trim();
        let content = content_part.trim();

        // Validate label name
        if !is_valid_label(label) {
            return Err(CellInputError::InvalidLabelName(label.to_string()));
        }

        // Check if it's a formula (using :=)
        let is_formula = input.contains(":=");

        // If formula syntax, prepend = if not already present
        let final_content = if is_formula && !content.starts_with('=') {
            format!("={}", content)
        } else {
            content.to_string()
        };

        return Ok(CellInput::Labeled {
            label: label.to_string(),
            content: final_content,
            is_formula,
        });
    }

    // No label, return plain input
    Ok(CellInput::Plain(input.to_string()))
}

/// Split input into label and content if it matches label syntax
fn split_label(input: &str) -> Option<(String, String)> {
    // Try := first (formula syntax)
    if let Some(pos) = input.find(":=") {
        let label = input[..pos].to_string();
        let content = input[pos + 2..].to_string();
        return Some((label, content));
    }

    // Try : (value syntax)
    // Must be careful not to match time values like "12:30"
    if let Some(pos) = input.find(':') {
        let label = &input[..pos];

        // Only treat as label if it starts with a letter or underscore
        // (not a digit, which would indicate time like "12:30")
        if let Some(first_char) = label.chars().next() {
            if first_char.is_ascii_alphabetic() || first_char == '_' {
                let content = input[pos + 1..].to_string();
                return Some((label.to_string(), content));
            }
        }
    }

    None
}

/// Check if a label name is valid
/// Must start with lowercase letter or underscore, contain only alphanumerics and underscores
fn is_valid_label(label: &str) -> bool {
    if label.is_empty() {
        return false;
    }

    let mut chars = label.chars();
    let first = chars.next().unwrap();

    // Must start with lowercase letter or underscore
    if !first.is_ascii_lowercase() && first != '_' {
        return false;
    }

    // Rest must be alphanumeric or underscore
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// What a cell's typed text means, once any label has been split off.
#[derive(Debug, Clone, PartialEq)]
pub enum CellEntry {
    /// Nothing but whitespace.
    Empty,
    /// Text starting with `=`, kept as typed.
    Formula(String),
    /// A number and its unit (dimensionless when none was typed).
    Number { value: f64, unit: Unit },
    /// `TRUE` or `FALSE`, typed in any case.
    Boolean(bool),
    /// A date or time typed in ISO form: its serial number (no unit) and
    /// the format it is shown in.
    Date { serial: f64, format: NumberFormat },
    /// Anything else, trimmed.
    Text(String),
}

impl CellEntry {
    /// The cell this entry describes.
    pub fn into_cell(self) -> Cell {
        match self {
            CellEntry::Empty => Cell::empty(),
            CellEntry::Formula(formula) => Cell::with_formula(formula),
            CellEntry::Number { value, unit } => Cell::new(value, unit),
            CellEntry::Boolean(value) => Cell::with_boolean(value),
            CellEntry::Date { serial, format } => {
                Cell::new(serial, Unit::dimensionless()).with_format(format)
            }
            CellEntry::Text(text) => Cell::with_text(text),
        }
    }
}

/// Currency codes accepted before the amount (`USD 100`).
const CURRENCY_PREFIXES: [&str; 3] = ["USD", "EUR", "GBP"];

/// Decide what typed text is.
///
/// - `=...` is a formula (the `=` must be the first character).
/// - Empty or whitespace-only text is empty.
/// - `TRUE` or `FALSE`, in any case (`true`, `False`), is a boolean, as
///   Excel reads it. Text that merely contains the word (`TRUE story`,
///   `'TRUE`) stays text.
/// - An ISO date or time is its serial number shown as a date or time:
///   `2024-01-31` (a date), `2024-01-31 14:30` or `2024-01-31 14:30:00` (a
///   date and time), `14:30` or `14:30:00` (a time). Only these
///   unambiguous forms are dates; `1/2` and `3-4` are not (see
///   [`parse_date_input`]).
/// - `15%` or `15 %` is the number 0.15 in the unit `%`.
/// - `$15` is 15 `$`; `USD 100`, `EUR 50.5` and `GBP 3` are amounts in that
///   currency (the code, one space, then the number).
/// - A number, then optionally whitespace and a unit (`100`, `-2.5`, `1e3`,
///   `100 m`, `15 $/ft`, `5 kg*m/s^2`). The unit is read with
///   [`parse_unit_lenient`], so unknown symbols become custom units
///   (`5 apples`).
/// - Anything else is text, including a number written against its unit
///   (`100m`) and numbers with thousands separators (`1,000`).
pub fn parse_cell_entry(input: &str, library: &UnitLibrary) -> CellEntry {
    if input.starts_with('=') {
        return CellEntry::Formula(input.to_string());
    }

    let input = input.trim();
    if input.is_empty() {
        return CellEntry::Empty;
    }

    if input.eq_ignore_ascii_case("TRUE") {
        return CellEntry::Boolean(true);
    }
    if input.eq_ignore_ascii_case("FALSE") {
        return CellEntry::Boolean(false);
    }
    if let Some((serial, format)) = parse_date_input(input) {
        return CellEntry::Date { serial, format };
    }

    if let Some(value) = parse_percentage(input) {
        return CellEntry::Number {
            value,
            unit: Unit::simple("%", BaseDimension::Custom("%".to_string())),
        };
    }

    if let Some((currency, value)) = parse_currency_first(input) {
        return CellEntry::Number {
            value,
            unit: parse_unit_lenient(currency, library),
        };
    }

    let mut parts = input.split_whitespace();
    let Some(first) = parts.next() else {
        return CellEntry::Empty;
    };
    match first.parse::<f64>() {
        Ok(value) => {
            let unit_text = parts.collect::<Vec<_>>().join(" ");
            let unit = if unit_text.is_empty() {
                Unit::dimensionless()
            } else {
                parse_unit_lenient(&unit_text, library)
            };
            CellEntry::Number { value, unit }
        }
        Err(_) => CellEntry::Text(input.to_string()),
    }
}

/// The unit a bare number typed over `previous` keeps: the storage unit of a
/// number that has one and is not a formula. `None` for a formula, text,
/// an error, an empty cell or a plain number.
pub fn inherited_unit(previous: &Cell) -> Option<&Unit> {
    let unit = previous.storage_unit();
    (previous.is_number() && !previous.is_formula() && !unit.is_dimensionless()).then_some(unit)
}

/// [`parse_cell_entry`] for text typed over a cell whose unit is
/// `previous_unit` (see [`inherited_unit`]): a bare number keeps that unit,
/// so `42` typed over `10 m` is `42 m`, and `20` typed over `15%` is `20%`.
///
/// A bare number is a number alone, without a unit, sign of currency or
/// percent: `42`, `-3.5`, `.5`, `5.`, `1e3`. Anything else (a number with
/// its own unit, which replaces the old one, `12%`, `$5`, a formula, text,
/// `1,000`) is read by [`parse_cell_entry`] as if nothing had been there.
pub fn parse_cell_entry_inheriting(
    input: &str,
    previous_unit: Option<&Unit>,
    library: &UnitLibrary,
) -> CellEntry {
    if let (Some(unit), Some(value)) = (previous_unit, bare_number(input)) {
        if !unit.is_dimensionless() {
            let value = if unit.canonical() == "%" {
                value / 100.0
            } else {
                value
            };
            return CellEntry::Number {
                value,
                unit: unit.clone(),
            };
        }
    }
    parse_cell_entry(input, library)
}

/// A finite number written alone (`42`, `-3.5`, `.5`, `1e3`), ignoring
/// surrounding whitespace; `None` for anything else, including `inf`.
fn bare_number(input: &str) -> Option<f64> {
    let text = input.trim();
    let starts_like_a_number = text
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-'));
    if !starts_like_a_number || text.contains(char::is_whitespace) {
        return None;
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// `15%` or `15 %` as the fraction 0.15.
fn parse_percentage(input: &str) -> Option<f64> {
    let number = input.strip_suffix('%')?.trim();
    number.parse::<f64>().ok().map(|value| value / 100.0)
}

/// Currency-first amounts: `$15`, `USD 100`, `EUR 50.5`, `GBP 3`.
fn parse_currency_first(input: &str) -> Option<(&str, f64)> {
    if let Some(number) = input.strip_prefix('$') {
        if let Ok(value) = number.parse::<f64>() {
            return Some(("$", value));
        }
    }
    CURRENCY_PREFIXES.iter().find_map(|code| {
        let number = input.strip_prefix(code)?.strip_prefix(' ')?;
        number.parse::<f64>().ok().map(|value| (*code, value))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_value() {
        let result = parse_cell_input("100").unwrap();
        assert_eq!(result, CellInput::Plain("100".to_string()));
    }

    #[test]
    fn test_plain_formula() {
        let result = parse_cell_input("=A1+A2").unwrap();
        assert_eq!(result, CellInput::Plain("=A1+A2".to_string()));
    }

    #[test]
    fn test_labeled_value() {
        let result = parse_cell_input("tax_rate: 0.15").unwrap();
        match result {
            CellInput::Labeled {
                label,
                content,
                is_formula,
            } => {
                assert_eq!(label, "tax_rate");
                assert_eq!(content, "0.15");
                assert!(!is_formula);
            }
            _ => panic!("Expected Labeled"),
        }
    }

    #[test]
    fn test_labeled_formula() {
        let result = parse_cell_input("total:= A1+A2").unwrap();
        match result {
            CellInput::Labeled {
                label,
                content,
                is_formula,
            } => {
                assert_eq!(label, "total");
                assert_eq!(content, "=A1+A2");
                assert!(is_formula);
            }
            _ => panic!("Expected Labeled"),
        }
    }

    #[test]
    fn test_labeled_formula_with_equals() {
        let result = parse_cell_input("total:= =A1+A2").unwrap();
        match result {
            CellInput::Labeled {
                label,
                content,
                is_formula,
            } => {
                assert_eq!(label, "total");
                assert_eq!(content, "=A1+A2");
                assert!(is_formula);
            }
            _ => panic!("Expected Labeled"),
        }
    }

    #[test]
    fn test_labeled_with_currency() {
        let result = parse_cell_input("price: $15").unwrap();
        match result {
            CellInput::Labeled {
                label,
                content,
                is_formula,
            } => {
                assert_eq!(label, "price");
                assert_eq!(content, "$15");
                assert!(!is_formula);
            }
            _ => panic!("Expected Labeled"),
        }
    }

    #[test]
    fn test_invalid_label_uppercase() {
        let result = parse_cell_input("Price: $15");
        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_label_starts_with_number() {
        // Labels starting with numbers are not recognized as labels, treated as plain
        let result = parse_cell_input("1price: $15").unwrap();
        assert_eq!(result, CellInput::Plain("1price: $15".to_string()));
    }

    #[test]
    fn test_time_not_treated_as_label() {
        // Times like "12:30" should be treated as plain values
        let result = parse_cell_input("12:30").unwrap();
        assert_eq!(result, CellInput::Plain("12:30".to_string()));
    }

    #[test]
    fn test_label_with_underscore() {
        let result = parse_cell_input("_private: 42").unwrap();
        match result {
            CellInput::Labeled { label, .. } => {
                assert_eq!(label, "_private");
            }
            _ => panic!("Expected Labeled"),
        }
    }

    #[test]
    fn test_label_with_numbers() {
        let result = parse_cell_input("value123: 42").unwrap();
        match result {
            CellInput::Labeled { label, .. } => {
                assert_eq!(label, "value123");
            }
            _ => panic!("Expected Labeled"),
        }
    }

    #[test]
    fn test_whitespace_handling() {
        let result = parse_cell_input("  tax_rate  :  0.15  ").unwrap();
        match result {
            CellInput::Labeled { label, content, .. } => {
                assert_eq!(label, "tax_rate");
                assert_eq!(content, "0.15");
            }
            _ => panic!("Expected Labeled"),
        }
    }

    // ---- parse_cell_entry ----

    fn entry(text: &str) -> CellEntry {
        parse_cell_entry(text, &UnitLibrary::new())
    }

    fn number(text: &str) -> (f64, Unit) {
        match entry(text) {
            CellEntry::Number { value, unit } => (value, unit),
            other => panic!("expected a number for {:?}, got {:?}", text, other),
        }
    }

    #[test]
    fn entry_empty() {
        assert_eq!(entry(""), CellEntry::Empty);
        assert_eq!(entry("   "), CellEntry::Empty);
    }

    #[test]
    fn entry_formula_needs_a_leading_equals() {
        assert_eq!(entry("=A1+1"), CellEntry::Formula("=A1+1".to_string()));
        // `=` after whitespace is not a formula here; `parse_cell_input` trims
        // before this step, so a cell typed " =A1" still becomes a formula.
        assert_eq!(entry(" =A1"), CellEntry::Text("=A1".to_string()));
    }

    #[test]
    fn entry_plain_numbers() {
        assert_eq!(number("100"), (100.0, Unit::dimensionless()));
        assert_eq!(number("-5"), (-5.0, Unit::dimensionless()));
        assert_eq!(number("+5"), (5.0, Unit::dimensionless()));
        assert_eq!(number("3.5"), (3.5, Unit::dimensionless()));
        assert_eq!(number("1e3"), (1000.0, Unit::dimensionless()));
    }

    #[test]
    fn entry_percentages_are_fractions() {
        let percent = Unit::simple("%", BaseDimension::Custom("%".to_string()));
        assert_eq!(number("15%"), (0.15, percent.clone()));
        assert_eq!(number("15 %"), (0.15, percent.clone()));
        assert_eq!(number("-2.5%"), (-0.025, percent));
        assert_eq!(entry("abc%"), CellEntry::Text("abc%".to_string()));
    }

    #[test]
    fn entry_currency_prefixes() {
        let (value, unit) = number("$15");
        assert_eq!(value, 15.0);
        assert_eq!(unit, Unit::simple("$", BaseDimension::Currency));
        assert_eq!(number("$-5").0, -5.0);
        let (value, unit) = number("USD 100");
        assert_eq!((value, unit.canonical()), (100.0, "USD"));
        assert_eq!(number("EUR 50.5").0, 50.5);
        assert_eq!(number("GBP 3").1.canonical(), "GBP");
        // Not currency amounts: a sign before `$`, no space after the code,
        // or a unit after the amount.
        assert_eq!(entry("-$5"), CellEntry::Text("-$5".to_string()));
        assert_eq!(entry("USD100"), CellEntry::Text("USD100".to_string()));
        assert_eq!(entry("$15/ft"), CellEntry::Text("$15/ft".to_string()));
    }

    #[test]
    fn entry_number_space_unit() {
        let (value, unit) = number("100 m");
        assert_eq!((value, unit.canonical()), (100.0, "m"));
        assert_eq!(number("100   m").1.canonical(), "m");
        assert_eq!(
            number("15 USD").1,
            Unit::simple("USD", BaseDimension::Currency)
        );
        assert_eq!(number("60 miles").1.canonical(), "miles");
        let (_, rate) = number("15 $/ft");
        assert_eq!(rate.canonical(), "$/ft");
        assert!(rate.is_compatible(&Unit::compound(
            "x",
            vec![(BaseDimension::Currency, 1)],
            vec![(BaseDimension::Length, 1)]
        )));
    }

    #[test]
    fn entry_units_use_the_unified_parser() {
        let library = UnitLibrary::new();
        for text in ["m^2", "kg*m/s^2", "USD/GB/month", "1/ft^2", "mi/hr^2"] {
            let (_, unit) = number(&format!("5 {}", text));
            assert_eq!(
                unit,
                crate::core::units::parse_unit(text, &library).unwrap()
            );
        }
        // Whitespace inside a unit is normalised.
        assert_eq!(number("15 $ / ft").1.canonical(), "$/ft");
    }

    #[test]
    fn entry_unknown_units_are_custom() {
        let (_, unit) = number("5 apples");
        assert_eq!(
            unit,
            Unit::simple("apples", BaseDimension::Custom("apples".to_string()))
        );
        assert_eq!(number("5 apples per day").1.canonical(), "apples per day");
    }

    #[test]
    fn entry_text() {
        assert_eq!(entry("abc"), CellEntry::Text("abc".to_string()));
        assert_eq!(entry("  abc  "), CellEntry::Text("abc".to_string()));
        // Starts with a digit but is not a number.
        assert_eq!(entry("12abc"), CellEntry::Text("12abc".to_string()));
        // A typed time is a time now (as in Excel); a clock that cannot be
        // one stays text.
        assert_eq!(
            entry("12:30"),
            CellEntry::Date {
                serial: 12.5 / 24.0,
                format: NumberFormat::Time
            }
        );
        assert_eq!(entry("25:30"), CellEntry::Text("25:30".to_string()));
        // A number written against its unit is text, as are thousands separators.
        assert_eq!(entry("100m"), CellEntry::Text("100m".to_string()));
        assert_eq!(entry("1,000"), CellEntry::Text("1,000".to_string()));
    }

    // ---- parse_cell_entry_inheriting ----

    fn inheriting(text: &str, previous: &str) -> CellEntry {
        let library = UnitLibrary::new();
        let cell = if previous.starts_with('=') {
            let mut cell = Cell::with_formula(previous);
            cell.set_value(crate::core::cell::CellValue::Number(3.0));
            cell.set_storage_unit(Unit::simple("m", BaseDimension::Length));
            cell
        } else {
            parse_cell_entry(previous, &library).into_cell()
        };
        parse_cell_entry_inheriting(text, inherited_unit(&cell), &library)
    }

    #[test]
    fn inheriting_keeps_the_unit_for_a_bare_number() {
        let m = Unit::simple("m", BaseDimension::Length);
        assert_eq!(
            inheriting("42", "10 m"),
            CellEntry::Number {
                value: 42.0,
                unit: m.clone()
            }
        );
        assert_eq!(
            inheriting("  7  ", "10 m"),
            CellEntry::Number {
                value: 7.0,
                unit: m.clone()
            }
        );
        assert_eq!(
            inheriting("5.", "10 m"),
            CellEntry::Number {
                value: 5.0,
                unit: m.clone()
            }
        );
        let (value, unit) = match inheriting("-3.5", "USD 1") {
            CellEntry::Number { value, unit } => (value, unit),
            other => panic!("{other:?}"),
        };
        assert_eq!((value, unit.canonical()), (-3.5, "USD"));
        // Fixed: the frontend's pattern did not count these as numbers.
        assert_eq!(
            inheriting(".5", "10 m"),
            CellEntry::Number {
                value: 0.5,
                unit: m.clone()
            }
        );
        assert_eq!(
            inheriting("1e3", "10 m"),
            CellEntry::Number {
                value: 1000.0,
                unit: m
            }
        );
    }

    #[test]
    fn inheriting_keeps_a_compound_unit_as_stored() {
        match inheriting("3", "5 kg*m/s^2") {
            CellEntry::Number { value, unit } => {
                assert_eq!(value, 3.0);
                assert_eq!(unit.canonical(), "kg*m/s^2");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn inheriting_reads_a_number_over_a_percentage_as_percent() {
        let percent = Unit::simple("%", BaseDimension::Custom("%".to_string()));
        assert_eq!(
            inheriting("20", "15%"),
            CellEntry::Number {
                value: 0.2,
                unit: percent.clone()
            }
        );
        assert_eq!(
            inheriting("20%", "15%"),
            CellEntry::Number {
                value: 0.2,
                unit: percent
            }
        );
    }

    #[test]
    fn inheriting_lets_a_typed_unit_replace_the_old_one() {
        assert_eq!(number_of(inheriting("42 ft", "10 m")).1.canonical(), "ft");
        assert_eq!(number_of(inheriting("12%", "10 m")).1.canonical(), "%");
        assert_eq!(number_of(inheriting("$5", "10 m")).1.canonical(), "$");
    }

    #[test]
    fn inheriting_leaves_everything_else_alone() {
        assert_eq!(
            inheriting("=A1*2", "10 m"),
            CellEntry::Formula("=A1*2".to_string())
        );
        assert_eq!(inheriting("", "10 m"), CellEntry::Empty);
        assert_eq!(
            inheriting("abc", "10 m"),
            CellEntry::Text("abc".to_string())
        );
        assert_eq!(
            inheriting("1,000", "10 m"),
            CellEntry::Text("1,000".to_string())
        );
        assert_eq!(
            number_of(inheriting("inf", "10 m")).1,
            Unit::dimensionless()
        );
    }

    #[test]
    fn inheriting_needs_a_number_with_a_unit_that_is_not_a_formula() {
        // No unit, text, an empty cell, or a formula: the number stays bare.
        for previous in ["5", "abc", "", "=A1"] {
            assert_eq!(
                number_of(inheriting("42", previous)).1,
                Unit::dimensionless(),
                "over {previous:?}"
            );
        }
    }

    fn number_of(entry: CellEntry) -> (f64, Unit) {
        match entry {
            CellEntry::Number { value, unit } => (value, unit),
            other => panic!("expected a number, got {:?}", other),
        }
    }

    #[test]
    fn entry_into_cell() {
        assert!(entry("").into_cell().is_empty());
        assert_eq!(entry("=A1").into_cell().formula(), Some("=A1"));
        let cell = entry("5 m").into_cell();
        assert_eq!(cell.as_number(), Some(5.0));
        assert_eq!(cell.storage_unit().canonical(), "m");
        assert_eq!(entry("hi").into_cell().as_text(), Some("hi"));
    }
}
