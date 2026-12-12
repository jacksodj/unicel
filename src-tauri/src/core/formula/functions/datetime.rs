//! Date and time functions. Dates are Excel serial day numbers.
//!
//! A date is a plain dimensionless number in Excel's 1900 date system:
//! serial 1 is 1900-01-01. A time of day is the fractional part, so 0.5 is
//! noon and 45292.75 is 2024-01-01 18:00.
//!
//! # The 1900 leap-year quirk
//! Excel pretends 1900-02-29 existed and gives it serial 60, so that serial
//! 61 is 1900-03-01. This module numbers days the same way, so every serial
//! means the date Excel shows for it, and `TEXT` formats it identically.
//! `YEAR`, `MONTH`, `DAY` and `WEEKDAY` of serial 60 report that fictitious
//! day as Excel does; date arithmetic (`EDATE`, `EOMONTH`, `DATEDIF`)
//! treats it as 1900-02-28, the nearest real date.
//!
//! Serials below 1 or beyond 9999-12-31 (2958465) are rejected.
//!
//! # Units
//! Serials, date parts and month counts must be dimensionless. Durations
//! come back with time units: `DAYS` and `DATEDIF` return days, months or
//! years that convert like any other time value.
//!
//! Wherever a date is expected, the ISO text forms `"yyyy-mm-dd"` and
//! `"yyyy-mm-dd hh:mm:ss"` are accepted too.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult, EvalValue};
use crate::core::units::Unit;
use chrono::{Datelike, Duration, Months, NaiveDate, NaiveDateTime};

/// Serial of 9999-12-31, the last date Excel supports.
const MAX_SERIAL: i64 = 2_958_465;
const SECONDS_PER_DAY: f64 = 86_400.0;

const SERIAL_RESULT: &str = "Dimensionless serial day number.";
const DATE_PART: &str =
    "Dimensionless. The date is a dimensionless serial number or ISO date text.";
const TIME_PART: &str =
    "Dimensionless. The time is a dimensionless serial number or ISO date-time text.";

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, arity, signature, summary, units| FunctionSpec {
        name,
        aliases: &[],
        arity,
        category: Category::DateTime,
        signature,
        summary,
        units,
        excel: ExcelExport::Native,
    };

    registry.builtin(
        spec(
            "TODAY",
            Arity::Exact(0),
            "TODAY()",
            "Serial number of the current date.",
            SERIAL_RESULT,
        ),
        |scope, _| Ok(EvalResult::scalar(datetime_to_serial(scope.now())?.floor())),
    );
    registry.builtin(
        spec(
            "NOW",
            Arity::Exact(0),
            "NOW()",
            "Serial number of the current date and time.",
            "Dimensionless serial day number; the fraction is the time of day.",
        ),
        |scope, _| Ok(EvalResult::scalar(datetime_to_serial(scope.now())?)),
    );
    registry.builtin(
        spec(
            "DATE",
            Arity::Exact(3),
            "DATE(year, month, day)",
            "Serial number of a date; months and days outside their normal range roll over.",
            "Dimensionless serial day number. Year, month and day must be dimensionless.",
        ),
        date,
    );
    registry.builtin(
        spec(
            "YEAR",
            Arity::Exact(1),
            "YEAR(date)",
            "Year of a date.",
            DATE_PART,
        ),
        |scope, args| date_part(scope, args, |(year, _, _)| f64::from(year)),
    );
    registry.builtin(
        spec(
            "MONTH",
            Arity::Exact(1),
            "MONTH(date)",
            "Month of a date, 1 to 12.",
            DATE_PART,
        ),
        |scope, args| date_part(scope, args, |(_, month, _)| f64::from(month)),
    );
    registry.builtin(
        spec(
            "DAY",
            Arity::Exact(1),
            "DAY(date)",
            "Day of the month of a date, 1 to 31.",
            DATE_PART,
        ),
        |scope, args| date_part(scope, args, |(_, _, day)| f64::from(day)),
    );
    registry.builtin(
        spec(
            "WEEKDAY",
            Arity::Between(1, 2),
            "WEEKDAY(date, [return_type])",
            "Day of the week as a number; return_type 1 counts Sunday as 1, 2 counts Monday as 1, 3 counts Monday as 0.",
            "Dimensionless. The date is a dimensionless serial number or ISO date text; return_type is dimensionless.",
        ),
        weekday,
    );
    registry.builtin(
        spec(
            "EDATE",
            Arity::Exact(2),
            "EDATE(start_date, months)",
            "The date a number of months after (or before) a date, kept within the month's last day.",
            "Dimensionless serial day number. Months must be dimensionless.",
        ),
        edate,
    );
    registry.builtin(
        spec(
            "EOMONTH",
            Arity::Exact(2),
            "EOMONTH(start_date, months)",
            "The last day of the month a number of months after (or before) a date.",
            "Dimensionless serial day number. Months must be dimensionless.",
        ),
        eomonth,
    );
    registry.builtin(
        spec(
            "DAYS",
            Arity::Exact(2),
            "DAYS(end_date, start_date)",
            "Number of whole days from the start date to the end date.",
            "Days (the day time unit), so the result converts to weeks or hours; Excel returns a bare number. Dates are dimensionless serial numbers or ISO date text.",
        ),
        days,
    );
    registry.builtin(
        spec(
            "DATEDIF",
            Arity::Exact(3),
            "DATEDIF(start_date, end_date, unit)",
            "Difference between two dates in complete years (\"Y\"), months (\"M\") or days (\"D\"), or the remainder in days (\"MD\", \"YD\") or months (\"YM\").",
            "A time unit matching the request: year for \"Y\", month for \"M\" and \"YM\", day for \"D\", \"MD\" and \"YD\"; Excel returns a bare number.",
        ),
        datedif,
    );
    registry.builtin(
        spec(
            "TIME",
            Arity::Exact(3),
            "TIME(hour, minute, second)",
            "Fraction of a day for a time; values past 24 hours wrap around.",
            "Dimensionless fraction of a day. Hour, minute and second must be dimensionless.",
        ),
        time,
    );
    registry.builtin(
        spec(
            "HOUR",
            Arity::Exact(1),
            "HOUR(time)",
            "Hour of a time, 0 to 23.",
            TIME_PART,
        ),
        |scope, args| time_part(scope, args, |seconds| seconds / 3600),
    );
    registry.builtin(
        spec(
            "MINUTE",
            Arity::Exact(1),
            "MINUTE(time)",
            "Minute of a time, 0 to 59.",
            TIME_PART,
        ),
        |scope, args| time_part(scope, args, |seconds| seconds / 60 % 60),
    );
    registry.builtin(
        spec(
            "SECOND",
            Arity::Exact(1),
            "SECOND(time)",
            "Second of a time, 0 to 59.",
            TIME_PART,
        ),
        |scope, args| time_part(scope, args, |seconds| seconds % 60),
    );
}

/// Day zero of the serial numbering from 1900-03-01 (serial 61) on.
fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or(NaiveDate::MIN)
}

/// The serial Excel gives its fictitious 1900-02-29.
const LEAP_1900: i64 = 60;

/// Year, month and day of a whole serial in Excel's 1900 date system,
/// including its two fictions: day 0 is "January 0, 1900" and day 60 is
/// the non-existent February 29, 1900. `None` outside 0 to 9999-12-31.
pub(super) fn serial_to_ymd(day: i64) -> Option<(i32, u32, u32)> {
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

/// Excel's `#NUM!`.
fn num_error(message: String) -> EvalError {
    EvalError::InvalidOperation(message)
}

fn out_of_range(what: impl std::fmt::Display) -> EvalError {
    num_error(format!(
        "Date out of range (serial 1 to {}): {}",
        MAX_SERIAL, what
    ))
}

/// Whole serial of a calendar date, checked against the supported range.
fn date_to_serial(date: NaiveDate) -> Result<f64, EvalError> {
    let days = date.signed_duration_since(epoch()).num_days();
    // Real days before 1900-03-01 sit one serial below the day count,
    // because Excel's serial 60 is a day that never happened.
    let serial = if days <= LEAP_1900 { days - 1 } else { days };
    if (1..=MAX_SERIAL).contains(&serial) {
        Ok(serial as f64)
    } else {
        Err(out_of_range(date))
    }
}

/// Serial of a date and time: whole days plus the fraction of the day.
fn datetime_to_serial(moment: NaiveDateTime) -> Result<f64, EvalError> {
    let day = date_to_serial(moment.date())?;
    let since_midnight = moment.signed_duration_since(moment.date().and_time(Default::default()));
    let seconds = since_midnight.num_milliseconds() as f64 / 1000.0;
    Ok(day + seconds / SECONDS_PER_DAY)
}

/// Calendar date of a serial (its time of day is dropped).
fn serial_to_date(serial: f64) -> Result<NaiveDate, EvalError> {
    if !serial.is_finite() || serial < 1.0 || serial >= (MAX_SERIAL + 1) as f64 {
        return Err(out_of_range(serial));
    }
    let day = serial.floor() as i64;
    // Serial 60 is not a real date; it reads as the day before it,
    // 1900-02-28, which is also where day 60 from the epoch falls.
    let days = if day < LEAP_1900 { day + 1 } else { day };
    epoch()
        .checked_add_signed(Duration::days(days))
        .ok_or_else(|| out_of_range(serial))
}

/// Parse `yyyy-mm-dd`, optionally followed by `hh:mm:ss`, to a serial.
fn parse_iso(scope: &CallScope<'_>, text: &str) -> Result<f64, EvalError> {
    let text = text.trim();
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return date_to_serial(date);
    }
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(moment) = NaiveDateTime::parse_from_str(text, format) {
            return datetime_to_serial(moment);
        }
    }
    Err(EvalError::InvalidOperation(format!(
        "{} cannot read \"{}\" as a date; use yyyy-mm-dd",
        scope.name(),
        text
    )))
}

/// A date-or-time argument as a raw serial: a dimensionless number, or ISO
/// text. The range is not checked here.
fn serial_arg(scope: &CallScope<'_>, expr: &Expr) -> Result<f64, EvalError> {
    let value = scope.eval(expr)?;
    match &value.value {
        EvalValue::Text(text) => parse_iso(scope, text),
        // Excel reads a logical value as the serial 1 or 0.
        EvalValue::Boolean(b) => Ok(if *b { 1.0 } else { 0.0 }),
        EvalValue::Number(serial) if value.unit.is_dimensionless() => Ok(*serial),
        EvalValue::Number(_) => Err(EvalError::InvalidOperation(format!(
            "{} needs a date as a dimensionless serial number, got: {}",
            scope.name(),
            value.unit
        ))),
    }
}

/// A date argument as a calendar date.
fn date_arg(scope: &CallScope<'_>, expr: &Expr) -> Result<NaiveDate, EvalError> {
    serial_to_date(serial_arg(scope, expr)?)
}

/// A dimensionless argument truncated toward zero, as Excel does for date
/// parts and month counts.
fn truncated(scope: &CallScope<'_>, expr: &Expr, what: &str) -> Result<i64, EvalError> {
    let value = scope
        .dimensionless(expr, &format!("{} {}", scope.name(), what))?
        .trunc();
    // Far beyond any date, and safely inside i64 arithmetic.
    if !value.is_finite() || value.abs() > 1e9 {
        return Err(num_error(format!(
            "{} {} is out of range: {}",
            scope.name(),
            what,
            value
        )));
    }
    Ok(value as i64)
}

/// First day of the month `months` after January of `year` (`months` may be
/// negative or exceed 11).
fn month_start(year: i64, months: i64) -> Option<NaiveDate> {
    let total = year.checked_mul(12)?.checked_add(months)?;
    let year = i32::try_from(total.div_euclid(12)).ok()?;
    NaiveDate::from_ymd_opt(year, total.rem_euclid(12) as u32 + 1, 1)
}

/// `date` moved by a number of months, clamped to the month's last day.
fn add_months(date: NaiveDate, months: i64) -> Option<NaiveDate> {
    let count = Months::new(u32::try_from(months.unsigned_abs()).ok()?);
    if months >= 0 {
        date.checked_add_months(count)
    } else {
        date.checked_sub_months(count)
    }
}

/// Serial of the first day of a month (`month0` counts from January = 0 and
/// may be negative or exceed 11), before any range check.
fn first_of_month_serial(year: i64, month0: i64) -> Option<i64> {
    let first = month_start(year, month0)?;
    let days = first.signed_duration_since(epoch()).num_days();
    Some(if days <= LEAP_1900 { days - 1 } else { days })
}

/// Days in a month of Excel's calendar, in which February 1900 has 29.
fn days_in_month(year: i64, month0: i64) -> Option<i64> {
    let first = month_start(year, month0)?;
    let next = month_start(year, month0 + 1)?;
    let real = next.signed_duration_since(first).num_days();
    Some(if (first.year(), first.month()) == (1900, 2) {
        real + 1
    } else {
        real
    })
}

/// A whole serial checked against the supported range.
fn checked_serial(serial: i64, what: impl std::fmt::Display) -> Result<EvalResult, EvalError> {
    if (1..=MAX_SERIAL).contains(&serial) {
        Ok(EvalResult::scalar(serial as f64))
    } else {
        Err(out_of_range(what))
    }
}

/// Year, month (from 0) and day of a date argument, in Excel's calendar.
fn ymd_arg(scope: &CallScope<'_>, expr: &Expr) -> Result<(i64, i64, i64), EvalError> {
    let serial = serial_arg(scope, expr)?;
    serial_to_date(serial)?;
    let (year, month, day) =
        serial_to_ymd(serial.floor() as i64).ok_or_else(|| out_of_range(serial))?;
    Ok((i64::from(year), i64::from(month) - 1, i64::from(day)))
}

fn date(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let mut year = truncated(scope, &args[0], "year")?;
    let month = truncated(scope, &args[1], "month")?;
    let day = truncated(scope, &args[2], "day")?;
    if !(0..=9999).contains(&year) {
        return Err(num_error(format!(
            "DATE year must be between 0 and 9999, got: {}",
            year
        )));
    }
    if year < 1900 {
        // Excel reads years 0 to 1899 as offsets from 1900.
        year += 1900;
    }
    let invalid = || out_of_range(format!("DATE({}, {}, {})", year, month, day));
    // The first of the month as a serial, then the day counted on in
    // serials, so a day that overflows across Excel's fictitious
    // 1900-02-29 lands where Excel puts it (`DATE(1900, 2, 29)` is 60).
    let first_serial = first_of_month_serial(year, month - 1).ok_or_else(invalid)?;
    let serial = first_serial.checked_add(day - 1).ok_or_else(invalid)?;
    if (1..=MAX_SERIAL).contains(&serial) {
        Ok(EvalResult::scalar(serial as f64))
    } else {
        Err(invalid())
    }
}

fn date_part(
    scope: &CallScope<'_>,
    args: &[Expr],
    part: fn((i32, u32, u32)) -> f64,
) -> Result<EvalResult, EvalError> {
    let serial = serial_arg(scope, &args[0])?;
    serial_to_date(serial)?;
    let ymd = serial_to_ymd(serial.floor() as i64).ok_or_else(|| out_of_range(serial))?;
    Ok(EvalResult::scalar(part(ymd)))
}

fn weekday(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let serial = serial_arg(scope, &args[0])?;
    serial_to_date(serial)?;
    let return_type = match args.get(1) {
        Some(expr) => truncated(scope, expr, "return_type")?,
        None => 1,
    };
    // Counted from the serial, as Excel does: serial 1 is a Sunday there
    // (the real 1900-01-01 was a Monday; the fictitious day shifts it).
    let from_monday = (serial.floor() as i64 + 5).rem_euclid(7);
    // Types 11 to 17 number the week from 1, starting on Monday to Sunday.
    let result = match return_type {
        1 => (from_monday + 1) % 7 + 1,
        2 => from_monday + 1,
        3 => from_monday,
        11..=17 => (from_monday - (return_type - 11)).rem_euclid(7) + 1,
        other => {
            return Err(num_error(format!(
                "WEEKDAY return_type must be 1, 2, 3 or 11 to 17, got: {}",
                other
            )))
        }
    };
    Ok(EvalResult::scalar(result as f64))
}

fn edate(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (year, month0, day) = ymd_arg(scope, &args[0])?;
    let months = truncated(scope, &args[1], "months")?;
    let what = || format!("{} months from serial date", months);
    // Same day of the month, pulled back to the month's last day.
    let last = days_in_month(year, month0 + months).ok_or_else(|| out_of_range(what()))?;
    let first = first_of_month_serial(year, month0 + months).ok_or_else(|| out_of_range(what()))?;
    checked_serial(first + day.min(last) - 1, what())
}

fn eomonth(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (year, month0, _) = ymd_arg(scope, &args[0])?;
    let months = truncated(scope, &args[1], "months")?;
    let what = || format!("{} months from serial date", months);
    let last = days_in_month(year, month0 + months).ok_or_else(|| out_of_range(what()))?;
    let first = first_of_month_serial(year, month0 + months).ok_or_else(|| out_of_range(what()))?;
    checked_serial(first + last - 1, what())
}

/// A duration in the named time unit, or a bare number if the library does
/// not define that unit.
fn duration(scope: &CallScope<'_>, amount: i64, unit: &str) -> EvalResult {
    EvalResult::new(
        amount as f64,
        scope
            .library()
            .get(unit)
            .cloned()
            .unwrap_or_else(Unit::dimensionless),
    )
}

fn days(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    // As in Excel: numbers are subtracted as they are, so a time of day
    // counts (`DAYS(3, 2.5)` is half a day); a date given as text is a
    // whole date.
    let moment = |expr: &Expr| -> Result<f64, EvalError> {
        let is_text = scope.eval(expr)?.is_text();
        let serial = serial_arg(scope, expr)?;
        serial_to_date(serial)?;
        Ok(if is_text { serial.floor() } else { serial })
    };
    let end = moment(&args[0])?;
    let start = moment(&args[1])?;
    let mut span = duration(scope, 0, "day");
    span.value = EvalValue::Number(end - start);
    Ok(span)
}

fn datedif(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let start = date_arg(scope, &args[0])?;
    let end = date_arg(scope, &args[1])?;
    let unit = scope.eval(&args[2])?;
    let unit = unit
        .as_text()
        .ok_or_else(|| {
            EvalError::InvalidOperation(
                "DATEDIF unit must be text: \"Y\", \"M\", \"D\", \"MD\", \"YM\" or \"YD\""
                    .to_string(),
            )
        })?
        .trim()
        .to_uppercase();
    // Order and whole-day differences come from the serials, so Excel's
    // fictitious 1900-02-29 (serial 60) counts as a day of its own.
    let start_serial = serial_arg(scope, &args[0])?.floor() as i64;
    let end_serial = serial_arg(scope, &args[1])?.floor() as i64;
    if start_serial > end_serial {
        return Err(num_error(format!(
            "DATEDIF start date ({}) is after the end date ({})",
            start, end
        )));
    }

    // Complete months: a month counts once the start's day of month is reached.
    let mut months = i64::from(end.year() - start.year()) * 12 + i64::from(end.month())
        - i64::from(start.month());
    if end.day() < start.day() {
        months -= 1;
    }
    // Days left after moving the start forward by whole months.
    let days_after = |whole_months: i64| {
        add_months(start, whole_months)
            .map(|moved| end.signed_duration_since(moved).num_days())
            .ok_or_else(|| out_of_range(end))
    };

    Ok(match unit.as_str() {
        "Y" => duration(scope, months / 12, "year"),
        "M" => duration(scope, months, "month"),
        "D" => duration(scope, end_serial - start_serial, "day"),
        "YM" => duration(scope, months % 12, "month"),
        "MD" => duration(scope, days_after(months)?, "day"),
        "YD" => duration(scope, days_after(months - months % 12)?, "day"),
        other => {
            return Err(num_error(format!(
                "DATEDIF unit must be \"Y\", \"M\", \"D\", \"MD\", \"YM\" or \"YD\", got: \"{}\"",
                other
            )))
        }
    })
}

fn time(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let mut seconds = 0;
    for (expr, what, length) in [
        (&args[0], "hour", 3600),
        (&args[1], "minute", 60),
        (&args[2], "second", 1),
    ] {
        let part = truncated(scope, expr, what)?;
        if part > 32_767 {
            return Err(num_error(format!(
                "TIME {} must not exceed 32767, got: {}",
                what, part
            )));
        }
        seconds += part * length;
    }
    if seconds < 0 {
        return Err(num_error("TIME must not be negative".to_string()));
    }
    Ok(EvalResult::scalar(
        (seconds % 86_400) as f64 / SECONDS_PER_DAY,
    ))
}

/// Apply `part` to the time of day in whole seconds (rounded to the nearest
/// second first, as Excel does).
fn time_part(
    scope: &CallScope<'_>,
    args: &[Expr],
    part: fn(i64) -> i64,
) -> Result<EvalResult, EvalError> {
    let serial = serial_arg(scope, &args[0])?;
    if !serial.is_finite() || serial < 0.0 || serial >= (MAX_SERIAL + 1) as f64 {
        return Err(out_of_range(serial));
    }
    let seconds = (serial.fract() * SECONDS_PER_DAY).round() as i64 % 86_400;
    Ok(EvalResult::scalar(part(seconds) as f64))
}
