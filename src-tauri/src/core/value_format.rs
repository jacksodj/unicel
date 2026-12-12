//! How values read as text: booleans, and the number formats that show a
//! number as a date or a time.
//!
//! Shared by the cell model, the formula engine, display and input, so it
//! depends on nothing in `core` but the unit library.
//!
//! # Dates are numbers with a format (D18, D26)
//! A date is an Excel serial day number in the 1900 date system: serial 1
//! is 1900-01-01, serial 60 Excel's fictitious 1900-02-29, serial 61
//! 1900-03-01; the fraction is the time of day. A [`NumberFormat`] only
//! changes how the number reads; arithmetic is unchanged.
//!
//! - [`format_serial`] writes a serial as ISO text (`2024-01-31`,
//!   `2024-01-31 14:30:00`, `14:30:00`), or `None` when the serial cannot be
//!   a date under that format (then the number is shown as a number).
//! - [`parse_date_input`] reads the ISO forms a user may type, and only
//!   those: `yyyy-mm-dd`, `yyyy-mm-dd hh:mm`, `yyyy-mm-dd hh:mm:ss`, `hh:mm`
//!   and `hh:mm:ss`. Nothing else is a date (`1/2`, `3-4` stay as they are).
//! - [`serial_in_days`] is the serial a value stands for: a plain number,
//!   or a duration in a day-based unit (seconds to days) converted to days.

use crate::core::units::{BaseDimension, Converter, Unit, UnitLibrary};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

/// How a boolean reads as text: `TRUE` or `FALSE`, as in Excel.
pub fn boolean_text(value: bool) -> &'static str {
    if value {
        "TRUE"
    } else {
        "FALSE"
    }
}

/// How a number is shown. A small, closed set: no custom format strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumberFormat {
    /// The number as it is (with its unit, if any).
    #[default]
    General,
    /// A date, `yyyy-mm-dd`.
    Date,
    /// A date and time, `yyyy-mm-dd hh:mm:ss`.
    DateTime,
    /// A time of day, `hh:mm:ss`.
    Time,
}

impl NumberFormat {
    /// Whether this is the default format.
    pub fn is_general(&self) -> bool {
        *self == NumberFormat::General
    }

    /// Whether the number is shown as a date or a time.
    pub fn is_date_or_time(&self) -> bool {
        !self.is_general()
    }

    /// The name stored in files: `general`, `date`, `datetime`, `time`.
    pub fn name(&self) -> &'static str {
        match self {
            NumberFormat::General => "general",
            NumberFormat::Date => "date",
            NumberFormat::DateTime => "datetime",
            NumberFormat::Time => "time",
        }
    }

    /// The format a stored name stands for (see [`NumberFormat::name`]).
    pub fn from_name(name: &str) -> Option<Self> {
        [
            NumberFormat::General,
            NumberFormat::Date,
            NumberFormat::DateTime,
            NumberFormat::Time,
        ]
        .into_iter()
        .find(|format| format.name().eq_ignore_ascii_case(name))
    }

    /// The Excel number format code that shows a number the same way, if
    /// the format is not General.
    pub fn excel_code(&self) -> Option<&'static str> {
        match self {
            NumberFormat::General => None,
            NumberFormat::Date => Some("yyyy-mm-dd"),
            NumberFormat::DateTime => Some("yyyy-mm-dd hh:mm:ss"),
            NumberFormat::Time => Some("hh:mm:ss"),
        }
    }
}

/// Serial of 9999-12-31, the last date Excel supports.
pub const MAX_SERIAL: i64 = 2_958_465;
/// The serial Excel gives its fictitious 1900-02-29.
const LEAP_1900: i64 = 60;
const SECONDS_PER_DAY: i64 = 86_400;

/// Day zero of the serial numbering from 1900-03-01 (serial 61) on.
fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or(NaiveDate::MIN)
}

/// Year, month and day of a whole serial in Excel's 1900 date system,
/// including its two fictions: day 0 is "January 0, 1900" and day 60 is
/// the non-existent February 29, 1900. `None` outside 0 to 9999-12-31.
pub fn serial_to_ymd(day: i64) -> Option<(i32, u32, u32)> {
    let from = |days: i64| {
        let date = epoch().checked_add_signed(Duration::try_days(days)?)?;
        Some((date.year(), date.month(), date.day()))
    };
    match day {
        0 => Some((1900, 1, 0)),
        // Before the fictitious day, serials run one ahead of real days.
        1..LEAP_1900 => from(day + 1),
        LEAP_1900 => Some((1900, 2, 29)),
        _ if day <= MAX_SERIAL => from(day),
        _ => None,
    }
}

/// The serial of a calendar date in Excel's 1900 date system, including
/// its 1900-02-29 (serial 60). `None` for a date that does not exist or is
/// outside 1900-01-01 to 9999-12-31.
pub fn ymd_to_serial(year: i32, month: u32, day: u32) -> Option<i64> {
    if (year, month, day) == (1900, 2, 29) {
        return Some(LEAP_1900);
    }
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    let days = date.signed_duration_since(epoch()).num_days();
    // Real days before 1900-03-01 sit one serial below the day count.
    let serial = if days <= LEAP_1900 { days - 1 } else { days };
    (1..=MAX_SERIAL).contains(&serial).then_some(serial)
}

/// A serial as ISO text under `format`; `None` for General, and for a
/// serial the format cannot show (negative, not finite, beyond 9999-12-31,
/// or before serial 1 for a format with a date part), which is then shown
/// as a number. Times are rounded to the nearest second, as Excel shows
/// them.
pub fn format_serial(serial: f64, format: NumberFormat) -> Option<String> {
    if !serial.is_finite() || serial < 0.0 || serial >= (MAX_SERIAL + 1) as f64 {
        return None;
    }
    let date = |day: i64| {
        let (year, month, day) = serial_to_ymd(day)?;
        Some(format!("{:04}-{:02}-{:02}", year, month, day))
    };
    // Whole seconds since serial 0, rounded, then split into day and time.
    let seconds = (serial * SECONDS_PER_DAY as f64).round() as i64;
    let (day, second_of_day) = (
        seconds.div_euclid(SECONDS_PER_DAY),
        seconds.rem_euclid(SECONDS_PER_DAY),
    );
    let clock = format!(
        "{:02}:{:02}:{:02}",
        second_of_day / 3600,
        second_of_day / 60 % 60,
        second_of_day % 60
    );
    match format {
        NumberFormat::General => None,
        NumberFormat::Date if serial >= 1.0 => date(serial.floor() as i64),
        NumberFormat::DateTime if day >= 1 => Some(format!("{} {}", date(day)?, clock)),
        NumberFormat::Time => Some(clock),
        NumberFormat::Date | NumberFormat::DateTime => None,
    }
}

/// Exactly `count` ASCII digits as a number.
fn digits(text: &str, count: usize) -> Option<u32> {
    (text.len() == count && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// `yyyy-mm-dd` as a serial.
fn parse_iso_date(text: &str) -> Option<i64> {
    let mut parts = text.split('-');
    let year = digits(parts.next()?, 4)?;
    let month = digits(parts.next()?, 2)?;
    let day = digits(parts.next()?, 2)?;
    if parts.next().is_some() {
        return None;
    }
    ymd_to_serial(i32::try_from(year).ok()?, month, day)
}

/// `hh:mm` or `hh:mm:ss` (the hour with one or two digits, 0 to 23) as a
/// fraction of a day.
fn parse_clock(text: &str) -> Option<f64> {
    let mut parts = text.split(':');
    let hour_text = parts.next()?;
    let hour = if hour_text.len() == 1 {
        digits(hour_text, 1)?
    } else {
        digits(hour_text, 2)?
    };
    let minute = digits(parts.next()?, 2)?;
    let second = match parts.next() {
        Some(second) => digits(second, 2)?,
        None => 0,
    };
    if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some(f64::from(hour * 3600 + minute * 60 + second) / SECONDS_PER_DAY as f64)
}

/// A date or time typed in one of the unambiguous ISO forms, as its serial
/// and the format it was typed in: `2024-01-31` (Date), `2024-01-31 14:30`
/// and `2024-01-31 14:30:00` (DateTime, a `T` may replace the space), and
/// `14:30` or `14:30:00` (Time). `1900-02-29` is serial 60, as in Excel.
/// Anything else is `None`, so `1/2`, `3-4` and `2024-1-5` are not dates.
pub fn parse_date_input(text: &str) -> Option<(f64, NumberFormat)> {
    let text = text.trim();
    if let Some(serial) = parse_iso_date(text) {
        return Some((serial as f64, NumberFormat::Date));
    }
    if let Some((date, clock)) = text.split_once([' ', 'T']) {
        let serial = parse_iso_date(date)?;
        let time = parse_clock(clock.trim_start())?;
        return Some((serial as f64 + time, NumberFormat::DateTime));
    }
    parse_clock(text).map(|time| (time, NumberFormat::Time))
}

/// Whether `unit` is a duration in a unit of a fixed number of days
/// (seconds, minutes, hours, days), so a date can be moved by it. Months,
/// quarters and years are not: their length in days varies.
pub fn is_day_based_duration(unit: &Unit) -> bool {
    const CALENDAR: [&str; 7] = [
        "month", "months", "quarter", "quarters", "year", "years", "yr",
    ];
    let exponents = unit.dimension().exponents();
    exponents.len() == 1
        && exponents.get(&BaseDimension::Time) == Some(&1)
        && !CALENDAR.contains(&unit.canonical())
}

/// The serial a value in `unit` stands for: the number itself when it has
/// no unit, a day-based duration converted to days, `None` for any other
/// unit.
pub fn serial_in_days(value: f64, unit: &Unit, library: &UnitLibrary) -> Option<f64> {
    if unit.is_dimensionless() {
        return Some(value);
    }
    if !is_day_based_duration(unit) {
        return None;
    }
    let day = library.get("day")?;
    Converter::new(library).convert_unit(value, unit, day).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serials_follow_excels_1900_calendar() {
        assert_eq!(serial_to_ymd(1), Some((1900, 1, 1)));
        assert_eq!(serial_to_ymd(59), Some((1900, 2, 28)));
        assert_eq!(serial_to_ymd(60), Some((1900, 2, 29)));
        assert_eq!(serial_to_ymd(61), Some((1900, 3, 1)));
        assert_eq!(ymd_to_serial(1900, 1, 1), Some(1));
        assert_eq!(ymd_to_serial(1900, 2, 28), Some(59));
        assert_eq!(ymd_to_serial(1900, 2, 29), Some(60));
        assert_eq!(ymd_to_serial(1900, 3, 1), Some(61));
        assert_eq!(ymd_to_serial(2024, 1, 31), Some(45_322));
        assert_eq!(ymd_to_serial(1899, 12, 31), None);
        assert_eq!(ymd_to_serial(2023, 2, 29), None);
        for serial in [1, 59, 60, 61, 45_322, MAX_SERIAL] {
            let (y, m, d) = serial_to_ymd(serial).unwrap();
            assert_eq!(ymd_to_serial(y, m, d), Some(serial), "{serial}");
        }
    }

    #[test]
    fn formats_write_iso_text() {
        assert_eq!(
            format_serial(45_322.0, NumberFormat::Date).as_deref(),
            Some("2024-01-31")
        );
        assert_eq!(
            format_serial(45_322.75, NumberFormat::Date).as_deref(),
            Some("2024-01-31")
        );
        assert_eq!(
            format_serial(45_322.604_166_666_67, NumberFormat::DateTime).as_deref(),
            Some("2024-01-31 14:30:00")
        );
        assert_eq!(
            format_serial(0.5, NumberFormat::Time).as_deref(),
            Some("12:00:00")
        );
        assert_eq!(
            format_serial(60.0, NumberFormat::Date).as_deref(),
            Some("1900-02-29")
        );
        // A second short of midnight rounds into the next day.
        assert_eq!(
            format_serial(1.999_999_99, NumberFormat::DateTime).as_deref(),
            Some("1900-01-02 00:00:00")
        );
        for (serial, format) in [
            (-1.0, NumberFormat::Date),
            (0.5, NumberFormat::Date),
            (1e12, NumberFormat::Date),
            (f64::NAN, NumberFormat::Time),
            (-0.5, NumberFormat::Time),
            (45_322.0, NumberFormat::General),
        ] {
            assert_eq!(format_serial(serial, format), None, "{serial} {format:?}");
        }
    }

    #[test]
    fn only_iso_forms_are_typed_dates() {
        assert_eq!(
            parse_date_input("2024-01-31"),
            Some((45_322.0, NumberFormat::Date))
        );
        assert_eq!(
            parse_date_input("1900-02-29"),
            Some((60.0, NumberFormat::Date))
        );
        let (serial, format) = parse_date_input("2024-01-31 14:30").unwrap();
        assert_eq!(format, NumberFormat::DateTime);
        assert!((serial - 45_322.604_166_666_67).abs() < 1e-9);
        assert_eq!(
            parse_date_input("2024-01-31T14:30:00").map(|(_, f)| f),
            Some(NumberFormat::DateTime)
        );
        assert_eq!(
            parse_date_input("14:30:00"),
            Some((0.604_166_666_666_666_6, NumberFormat::Time))
        );
        assert_eq!(
            parse_date_input("9:05"),
            Some((545.0 / 1440.0, NumberFormat::Time))
        );
        for text in [
            "1/2",
            "3-4",
            "2024-1-5",
            "2024-13-01",
            "2024-02-30",
            "24:00",
            "12:60",
            "1899-12-31",
            "2024-01-31 25:00",
            "2024-01-31x",
            "12:30:00:00",
            "",
            "abc",
            "45322",
        ] {
            assert_eq!(parse_date_input(text), None, "{text:?}");
        }
    }

    #[test]
    fn names_and_excel_codes() {
        for format in [
            NumberFormat::General,
            NumberFormat::Date,
            NumberFormat::DateTime,
            NumberFormat::Time,
        ] {
            assert_eq!(NumberFormat::from_name(format.name()), Some(format));
        }
        assert_eq!(NumberFormat::from_name("fancy"), None);
        assert_eq!(NumberFormat::Date.excel_code(), Some("yyyy-mm-dd"));
        assert_eq!(NumberFormat::General.excel_code(), None);
    }
}
