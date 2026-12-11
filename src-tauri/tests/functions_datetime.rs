//! Date and time functions: serial numbers, Excel's overflow rules, leap
//! years, unit-carrying durations and a pinned clock.

use chrono::{NaiveDate, NaiveDateTime};
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::UnitLibrary;

/// A context with no cells and a fixed clock.
struct PinnedClock(NaiveDateTime);

impl EvalContext for PinnedClock {
    fn cell(&self, _addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(CellContent::Missing)
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }

    fn now(&self) -> NaiveDateTime {
        self.0
    }
}

fn eval(formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr = parse_formula(formula).expect("formula parses");
    Evaluator::new(&library).eval(&expr)
}

fn eval_at(moment: NaiveDateTime, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr = parse_formula(formula).expect("formula parses");
    Evaluator::with_context(&library, &PinnedClock(moment)).eval(&expr)
}

/// Value of a formula that must return a dimensionless number.
fn text(formula: &str) -> String {
    let result = eval(formula).unwrap_or_else(|e| panic!("{formula}: {e}"));
    result.as_text().expect("text").to_string()
}

fn number(formula: &str) -> f64 {
    let result = eval(formula).unwrap_or_else(|e| panic!("{formula}: {e}"));
    assert!(
        result.unit.is_dimensionless(),
        "{formula}: unexpected unit {}",
        result.unit
    );
    result.as_number().expect("a number")
}

/// Value and canonical unit of a formula.
fn quantity(formula: &str) -> (f64, String) {
    let result = eval(formula).unwrap_or_else(|e| panic!("{formula}: {e}"));
    (
        result.as_number().expect("a number"),
        result.unit.canonical().to_string(),
    )
}

fn assert_invalid(formula: &str) {
    assert!(
        matches!(eval(formula), Err(EvalError::InvalidOperation(_))),
        "{formula}: expected an invalid-operation error, got {:?}",
        eval(formula)
    );
}

#[test]
fn date_returns_known_serials() {
    assert_eq!(number("=DATE(2024, 1, 1)"), 45292.0);
    assert_eq!(number("=DATE(2000, 1, 1)"), 36526.0);
    assert_eq!(number("=DATE(1900, 3, 1)"), 61.0);
    assert_eq!(number("=DATE(2008, 1, 1)"), 39448.0);
    assert_eq!(number("=DATE(9999, 12, 31)"), 2958465.0);
    // Years below 1900 are offsets from 1900, as in Excel.
    assert_eq!(number("=DATE(108, 1, 2)"), 39449.0);
    // Parts are truncated.
    assert_eq!(number("=DATE(2024.9, 1.9, 1.9)"), 45292.0);
}

#[test]
fn date_rolls_months_and_days_over() {
    assert_eq!(number("=DATE(2023, 14, 1)"), number("=DATE(2024, 2, 1)"));
    assert_eq!(number("=DATE(2024, 0, 1)"), number("=DATE(2023, 12, 1)"));
    assert_eq!(number("=DATE(2024, -1, 1)"), number("=DATE(2023, 11, 1)"));
    assert_eq!(
        number("=DATE(2024, -12, 15)"),
        number("=DATE(2022, 12, 15)")
    );
    assert_eq!(number("=DATE(2024, 3, 0)"), number("=DATE(2024, 2, 29)"));
    assert_eq!(number("=DATE(2023, 3, 0)"), number("=DATE(2023, 2, 28)"));
    assert_eq!(number("=DATE(2024, 1, -1)"), number("=DATE(2023, 12, 30)"));
    assert_eq!(number("=DATE(2024, 1, 35)"), number("=DATE(2024, 2, 4)"));
    assert_eq!(number("=DATE(2008, 1, 366)"), number("=DATE(2008, 12, 31)"));
    assert_eq!(number("=DATE(2024, 13, 32)"), number("=DATE(2025, 2, 1)"));
}

#[test]
fn date_rejects_out_of_range_and_non_numbers() {
    assert_invalid("=DATE(-1, 1, 1)");
    assert_invalid("=DATE(10000, 1, 1)");
    assert_invalid("=DATE(9999, 12, 32)");
    assert_invalid("=DATE(1900, 1, -5)");
    assert_invalid("=DATE(2024m, 1, 1)");
    assert_invalid("=DATE(2024, 1month, 1)");
    assert_invalid("=DATE(2024, 1, 1day)");
    assert_invalid("=DATE(\"2024\", 1, 1)");
    assert_invalid("=DATE(2024, 1)");
}

#[test]
fn leap_years_follow_the_real_calendar() {
    assert_eq!(number("=DATE(2024, 2, 29)"), 45351.0);
    assert_eq!(number("=DATE(2024, 3, 1)"), 45352.0);
    assert_eq!(number("=MONTH(45351)"), 2.0);
    assert_eq!(number("=DAY(45351)"), 29.0);
    // 2000 is a leap year.
    assert_eq!(number("=DATE(2000, 2, 29)"), 36585.0);
    assert_eq!(number("=DATE(2000, 3, 1)"), 36586.0);
    // 2100 is not.
    assert_eq!(number("=DATE(2100, 2, 29)"), number("=DATE(2100, 3, 1)"));
}

#[test]
fn early_1900_serials_match_excel() {
    // Excel's 1900 date system: serial 1 is 1 January 1900.
    assert_eq!(number("=DATE(1900, 1, 1)"), 1.0);
    assert_eq!(number("=DATE(1900, 2, 28)"), 59.0);
    assert_eq!(number("=DATE(1900, 3, 1)"), 61.0);
    assert_eq!(number("=YEAR(1)"), 1900.0);
    assert_eq!(number("=MONTH(1)"), 1.0);
    assert_eq!(number("=DAY(1)"), 1.0);
    assert_eq!(number("=DAY(59)"), 28.0);
    assert_eq!(number("=DAY(61)"), 1.0);
    assert_eq!(number("=MONTH(61)"), 3.0);

    // Excel pretends 29 February 1900 existed and calls it serial 60.
    assert_eq!(number("=DATE(1900, 2, 29)"), 60.0);
    assert_eq!(number("=DATE(1900, 1, 60)"), 60.0);
    assert_eq!(number("=DATE(1900, 3, 0)"), 60.0);
    assert_eq!(number("=DAY(60)"), 29.0);
    assert_eq!(number("=MONTH(60)"), 2.0);
    assert_eq!(number("=YEAR(60)"), 1900.0);

    // Weekdays count from the serial, as in Excel: serial 1 is a Sunday.
    assert_eq!(number("=WEEKDAY(1)"), 1.0);
    assert_eq!(number("=WEEKDAY(2)"), 2.0);
    assert_eq!(number("=WEEKDAY(61)"), 5.0);
    // A modern date is unaffected: 1 January 2024 was a Monday.
    assert_eq!(number("=WEEKDAY(DATE(2024, 1, 1))"), 2.0);

    // TEXT and the date functions agree on every early serial.
    assert_eq!(text("=TEXT(1, \"yyyy-mm-dd\")"), "1900-01-01");
    assert_eq!(
        text("=TEXT(DATE(1900, 2, 28), \"yyyy-mm-dd\")"),
        "1900-02-28"
    );
    assert_eq!(text("=TEXT(60, \"yyyy-mm-dd\")"), "1900-02-29");
    assert_eq!(
        text("=TEXT(DATE(1900, 3, 1), \"yyyy-mm-dd\")"),
        "1900-03-01"
    );
}

#[test]
fn year_month_and_day_read_a_serial() {
    assert_eq!(number("=YEAR(45292)"), 2024.0);
    assert_eq!(number("=MONTH(45292)"), 1.0);
    assert_eq!(number("=DAY(45292)"), 1.0);
    // The time of day does not change the date.
    assert_eq!(number("=DAY(45292.99)"), 1.0);
    assert_eq!(number("=YEAR(39448)"), 2008.0);
    assert_eq!(number("=MONTH(DATE(2011, 4, 15))"), 4.0);
    assert_eq!(number("=DAY(DATE(2011, 4, 15))"), 15.0);
    assert_eq!(number("=YEAR(2958465)"), 9999.0);
    assert_eq!(number("=DAY(2958465.5)"), 31.0);
}

#[test]
fn serials_outside_the_supported_range_are_errors() {
    for formula in [
        "=YEAR(0)",
        "=YEAR(0.5)",
        "=MONTH(-1)",
        "=DAY(2958466)",
        "=WEEKDAY(0)",
        "=EDATE(0, 1)",
        "=EOMONTH(-3, 1)",
        "=DAYS(0, 1)",
        "=DATEDIF(0, 10, \"D\")",
        "=EDATE(DATE(9999, 12, 1), 1)",
        "=EDATE(DATE(1900, 3, 1), -3)",
        "=EOMONTH(DATE(9999, 12, 1), 1)",
    ] {
        assert_invalid(formula);
    }
}

#[test]
fn date_arguments_reject_units() {
    for formula in [
        "=YEAR(45292m)",
        "=MONTH(45292day)",
        "=DAY($45292)",
        "=WEEKDAY(45292kg)",
        "=WEEKDAY(45292, 1m)",
        "=EDATE(45292day, 1)",
        "=EDATE(45292, 1month)",
        "=EOMONTH(45292, 1month)",
        "=DAYS(45292day, 45291)",
        "=DATEDIF(45292, 45293day, \"D\")",
        "=HOUR(0.5day)",
        "=MINUTE(30min)",
        "=SECOND(30s)",
        "=TIME(1hr, 0, 0)",
    ] {
        assert_invalid(formula);
    }
}

#[test]
fn iso_text_is_accepted_as_a_date() {
    assert_eq!(number("=YEAR(\"2024-02-29\")"), 2024.0);
    assert_eq!(number("=MONTH(\"2024-02-29\")"), 2.0);
    assert_eq!(number("=DAY(\"2024-02-29\")"), 29.0);
    assert_eq!(number("=DAY(\"2024-02-29 23:59:59\")"), 29.0);
    assert_eq!(number("=WEEKDAY(\"2024-01-01\")"), 2.0);
    assert_eq!(
        number("=EDATE(\"2024-01-31\", 1)"),
        number("=DATE(2024, 2, 29)")
    );
    assert_eq!(
        number("=EOMONTH(\"2024-01-15\", 0)"),
        number("=DATE(2024, 1, 31)")
    );
    assert_eq!(quantity("=DAYS(\"2021-03-15\", \"2021-02-01\")").0, 42.0);
    assert_eq!(
        quantity("=DATEDIF(\"2001-01-01\", \"2003-01-01\", \"Y\")").0,
        2.0
    );
    assert_eq!(number("=HOUR(\"2024-01-01 18:30:15\")"), 18.0);
    assert_eq!(number("=MINUTE(\"2024-01-01 18:30:15\")"), 30.0);
    assert_eq!(number("=SECOND(\"2024-01-01 18:30:15\")"), 15.0);

    for formula in [
        "=YEAR(\"next tuesday\")",
        "=MONTH(\"01/02/2024\")",
        "=DAY(\"2024-02-30\")",
        "=WEEKDAY(\"\")",
        "=EDATE(\"2024-13-01\", 1)",
        "=EOMONTH(\"yesterday\", 0)",
        "=DAYS(\"2024-01-01\", \"soon\")",
        "=DATEDIF(\"x\", \"2024-01-01\", \"D\")",
        "=YEAR(\"1850-01-01\")",
        "=HOUR(\"noon\")",
    ] {
        assert_invalid(formula);
    }
}

#[test]
fn weekday_supports_the_return_types() {
    // 2024-01-01 was a Monday, 2024-01-07 a Sunday, 2024-01-06 a Saturday.
    assert_eq!(number("=WEEKDAY(45292)"), 2.0);
    assert_eq!(number("=WEEKDAY(45292, 1)"), 2.0);
    assert_eq!(number("=WEEKDAY(45292, 2)"), 1.0);
    assert_eq!(number("=WEEKDAY(45292, 3)"), 0.0);
    assert_eq!(number("=WEEKDAY(45298, 1)"), 1.0);
    assert_eq!(number("=WEEKDAY(45298, 2)"), 7.0);
    assert_eq!(number("=WEEKDAY(45298, 3)"), 6.0);
    assert_eq!(number("=WEEKDAY(45297)"), 7.0);
    // Excel's documented example: 2008-02-14 was a Thursday.
    assert_eq!(number("=WEEKDAY(DATE(2008, 2, 14))"), 5.0);
    assert_eq!(number("=WEEKDAY(DATE(2008, 2, 14), 2)"), 4.0);
    assert_eq!(number("=WEEKDAY(DATE(2008, 2, 14), 3)"), 3.0);
    // Types 11 to 17 start the week on Monday to Sunday.
    assert_eq!(number("=WEEKDAY(45292, 11)"), 1.0);
    assert_eq!(number("=WEEKDAY(45292, 12)"), 7.0);
    assert_eq!(number("=WEEKDAY(45292, 17)"), 2.0);
    // Agrees with Excel even before March 1900: serial 1 is a Sunday.
    assert_eq!(number("=WEEKDAY(1)"), 1.0);

    assert_invalid("=WEEKDAY(45292, 4)");
    assert_invalid("=WEEKDAY(45292, 0)");
    assert_invalid("=WEEKDAY(\"monday\")");
}

#[test]
fn edate_clamps_to_the_end_of_the_month() {
    // Excel's documented examples, from 2011-01-15.
    assert_eq!(number("=EDATE(DATE(2011, 1, 15), 1)"), 40589.0);
    assert_eq!(number("=EDATE(DATE(2011, 1, 15), -1)"), 40527.0);
    assert_eq!(number("=EDATE(DATE(2011, 1, 15), 2)"), 40617.0);

    assert_eq!(
        number("=EDATE(DATE(2024, 1, 31), 1)"),
        number("=DATE(2024, 2, 29)")
    );
    assert_eq!(
        number("=EDATE(DATE(2023, 1, 31), 1)"),
        number("=DATE(2023, 2, 28)")
    );
    assert_eq!(
        number("=EDATE(DATE(2024, 3, 31), -1)"),
        number("=DATE(2024, 2, 29)")
    );
    assert_eq!(
        number("=EDATE(DATE(2024, 2, 29), 12)"),
        number("=DATE(2025, 2, 28)")
    );
    assert_eq!(
        number("=EDATE(DATE(2024, 11, 30), 3)"),
        number("=DATE(2025, 2, 28)")
    );
    // Months are truncated and the time of day is dropped.
    assert_eq!(number("=EDATE(45292.75, 1.9)"), number("=DATE(2024, 2, 1)"));
    assert_invalid("=EDATE(45292, \"one\")");
}

#[test]
fn eomonth_returns_the_last_day_of_a_month() {
    // Excel's documented examples, from 2011-01-01.
    assert_eq!(number("=EOMONTH(DATE(2011, 1, 1), 1)"), 40602.0);
    assert_eq!(number("=EOMONTH(DATE(2011, 1, 1), -3)"), 40482.0);

    assert_eq!(
        number("=EOMONTH(DATE(2024, 2, 10), 0)"),
        number("=DATE(2024, 2, 29)")
    );
    assert_eq!(
        number("=EOMONTH(DATE(2023, 2, 10), 0)"),
        number("=DATE(2023, 2, 28)")
    );
    assert_eq!(
        number("=EOMONTH(DATE(2024, 12, 31), 2)"),
        number("=DATE(2025, 2, 28)")
    );
    assert_eq!(
        number("=EOMONTH(DATE(2024, 1, 31), -2)"),
        number("=DATE(2023, 11, 30)")
    );
    assert_eq!(number("=EOMONTH(DATE(9999, 12, 1), 0)"), 2958465.0);
    assert_invalid("=EOMONTH(45292, \"x\")");
}

#[test]
fn days_carries_the_day_unit_and_converts() {
    assert_eq!(
        quantity("=DAYS(DATE(2021, 3, 15), DATE(2021, 2, 1))"),
        (42.0, "day".to_string())
    );
    assert_eq!(
        quantity("=DAYS(DATE(2021, 2, 1), DATE(2021, 3, 15))"),
        (-42.0, "day".to_string())
    );
    // Numbers are subtracted as they are, so the time of day counts;
    // a date given as text is a whole date.
    assert!((quantity("=DAYS(45293.9, 45292.1)").0 - 1.8).abs() < 1e-9);
    assert_eq!(
        quantity("=DAYS(\"2024-01-02 18:00:00\", \"2024-01-01\")").0,
        1.0
    );

    let (hours, unit) = quantity("=CONVERT(DAYS(DATE(2024, 3, 1), DATE(2024, 2, 28)), 1hr)");
    assert_eq!(unit, "hr");
    assert!((hours - 48.0).abs() < 1e-9, "got {hours}");

    // A daily rate times a number of days cancels the time unit.
    let earned = eval("=100$/day * DAYS(DATE(2024, 1, 31), DATE(2024, 1, 1))").unwrap();
    assert_eq!(earned.as_number(), Some(3000.0));
    assert_eq!(earned.unit.canonical(), "$");

    assert_invalid("=DAYS(45292)");
}

#[test]
fn datedif_matches_excel_examples() {
    let start = "DATE(2001, 6, 1)";
    let end = "DATE(2002, 8, 15)";
    let datedif = |unit: &str| quantity(&format!("=DATEDIF({start}, {end}, \"{unit}\")"));

    assert_eq!(
        quantity("=DATEDIF(DATE(2001, 1, 1), DATE(2003, 1, 1), \"Y\")"),
        (2.0, "year".to_string())
    );
    assert_eq!(datedif("D"), (440.0, "day".to_string()));
    assert_eq!(datedif("YD"), (75.0, "day".to_string()));
    assert_eq!(datedif("Y"), (1.0, "year".to_string()));
    assert_eq!(datedif("M"), (14.0, "month".to_string()));
    assert_eq!(datedif("YM"), (2.0, "month".to_string()));
    assert_eq!(datedif("MD"), (14.0, "day".to_string()));
    // Case does not matter.
    assert_eq!(datedif("yd"), (75.0, "day".to_string()));

    // Microsoft's age example: 2014-01-01 to 2016-05-06 is 2 years, 4
    // months and 5 days.
    let age = |unit: &str| {
        quantity(&format!(
            "=DATEDIF(DATE(2014, 1, 1), DATE(2016, 5, 6), \"{unit}\")"
        ))
        .0
    };
    assert_eq!((age("Y"), age("YM"), age("MD")), (2.0, 4.0, 5.0));
}

#[test]
fn datedif_counts_only_complete_periods() {
    let months = |start: &str, end: &str| quantity(&format!("=DATEDIF({start}, {end}, \"M\")")).0;
    assert_eq!(months("DATE(2024, 1, 31)", "DATE(2024, 2, 29)"), 0.0);
    assert_eq!(months("DATE(2024, 1, 15)", "DATE(2024, 2, 14)"), 0.0);
    assert_eq!(months("DATE(2024, 1, 15)", "DATE(2024, 2, 15)"), 1.0);
    assert_eq!(
        quantity("=DATEDIF(DATE(2020, 2, 29), DATE(2021, 2, 28), \"Y\")").0,
        0.0
    );
    assert_eq!(
        quantity("=DATEDIF(DATE(2020, 2, 29), DATE(2024, 2, 29), \"Y\")").0,
        4.0
    );
    assert_eq!(
        quantity("=DATEDIF(DATE(2024, 3, 5), DATE(2024, 3, 5), \"D\")").0,
        0.0
    );
    // "MD" never goes negative across a short month.
    assert_eq!(
        quantity("=DATEDIF(DATE(2023, 1, 31), DATE(2023, 3, 1), \"MD\")").0,
        1.0
    );
}

#[test]
fn datedif_results_convert_like_any_duration() {
    let (days, unit) =
        quantity("=CONVERT(DATEDIF(DATE(2001, 1, 1), DATE(2003, 1, 1), \"Y\"), 1month)");
    assert_eq!(unit, "month");
    assert!((days - 24.0).abs() < 1e-9, "got {days}");
}

#[test]
fn datedif_rejects_bad_input() {
    assert_invalid("=DATEDIF(DATE(2024, 1, 2), DATE(2024, 1, 1), \"D\")");
    assert_invalid("=DATEDIF(45292, 45300, \"W\")");
    assert_invalid("=DATEDIF(45292, 45300, 1)");
    assert_invalid("=DATEDIF(45292, 45300)");
}

#[test]
fn time_builds_a_fraction_of_a_day() {
    assert_eq!(number("=TIME(12, 0, 0)"), 0.5);
    assert_eq!(number("=TIME(18, 0, 0)"), 0.75);
    assert_eq!(number("=TIME(0, 0, 0)"), 0.0);
    assert!((number("=TIME(16, 48, 10)") - 0.7001157407).abs() < 1e-9);
    // Overflow wraps around, as in Excel.
    assert_eq!(number("=TIME(27, 0, 0)"), 0.125);
    assert_eq!(number("=TIME(0, 750, 0)"), number("=TIME(12, 30, 0)"));
    assert_eq!(number("=TIME(0, 0, 2000)"), number("=TIME(0, 33, 20)"));
    assert_eq!(number("=TIME(24, 0, 0)"), 0.0);
    assert_eq!(number("=TIME(1, -30, 0)"), number("=TIME(0, 30, 0)"));
    // Parts are truncated.
    assert_eq!(number("=TIME(12.9, 0.9, 0.9)"), 0.5);

    assert_invalid("=TIME(-1, 0, 0)");
    assert_invalid("=TIME(32768, 0, 0)");
    assert_invalid("=TIME(\"noon\", 0, 0)");
}

#[test]
fn hour_minute_and_second_read_the_day_fraction() {
    assert_eq!(number("=HOUR(0.75)"), 18.0);
    assert_eq!(number("=MINUTE(0.75)"), 0.0);
    assert_eq!(number("=HOUR(TIME(16, 48, 10))"), 16.0);
    assert_eq!(number("=MINUTE(TIME(16, 48, 10))"), 48.0);
    assert_eq!(number("=SECOND(TIME(16, 48, 10))"), 10.0);
    // The date part is ignored.
    assert_eq!(number("=HOUR(45292.5)"), 12.0);
    assert_eq!(number("=HOUR(DATE(2024, 1, 1) + TIME(23, 59, 59))"), 23.0);
    assert_eq!(number("=MINUTE(DATE(2024, 1, 1) + TIME(23, 59, 59))"), 59.0);
    assert_eq!(number("=SECOND(DATE(2024, 1, 1) + TIME(23, 59, 59))"), 59.0);
    // Rounded to the nearest second first: 0.1 s short of 13:00:00.
    assert_eq!(number("=HOUR(12.9999/24 + 0.26/86400)"), 13.0);
    assert_eq!(number("=MINUTE(12.9999/24 + 0.26/86400)"), 0.0);
    assert_eq!(number("=SECOND(12.9999/24 + 0.26/86400)"), 0.0);
    assert_eq!(number("=HOUR(0)"), 0.0);

    assert_invalid("=HOUR(-0.5)");
    assert_invalid("=MINUTE(\"x\")");
    assert_invalid("=SECOND(2958466)");
}

#[test]
fn today_and_now_read_the_context_clock() {
    let moment = NaiveDate::from_ymd_opt(2024, 6, 15)
        .unwrap()
        .and_hms_opt(18, 0, 0)
        .unwrap();

    let today = eval_at(moment, "=TODAY()").unwrap();
    assert_eq!(today.as_number(), Some(45458.0));
    assert!(today.unit.is_dimensionless());

    let now = eval_at(moment, "=NOW()").unwrap();
    assert_eq!(now.as_number(), Some(45458.75));
    assert!(now.unit.is_dimensionless());

    let part = |formula: &str| eval_at(moment, formula).unwrap().as_number().unwrap();
    assert_eq!(part("=YEAR(TODAY())"), 2024.0);
    assert_eq!(part("=MONTH(TODAY())"), 6.0);
    assert_eq!(part("=DAY(TODAY())"), 15.0);
    assert_eq!(part("=HOUR(NOW())"), 18.0);
    assert_eq!(part("=NOW() - TODAY()"), 0.75);
    assert_eq!(part("=TODAY() - DATE(2024, 1, 1)"), 166.0);

    // Just before midnight is still the same day.
    let late = NaiveDate::from_ymd_opt(2024, 2, 29)
        .unwrap()
        .and_hms_opt(23, 59, 59)
        .unwrap();
    assert_eq!(
        eval_at(late, "=TODAY()").unwrap().as_number(),
        Some(45351.0)
    );
    assert_eq!(
        eval_at(late, "=SECOND(NOW())").unwrap().as_number(),
        Some(59.0)
    );

    assert!(eval_at(moment, "=TODAY(1)").is_err());
    assert!(eval_at(moment, "=NOW(1)").is_err());
}

#[test]
fn the_default_clock_gives_a_current_serial() {
    // Without a pinned clock the functions read the system time.
    let today = number("=TODAY()");
    assert!(today >= 45292.0 && today.fract() == 0.0, "got {today}");
    let now = number("=NOW()");
    assert!(now >= today && now < today + 2.0, "got {now}");
}

#[test]
fn the_fictitious_day_keeps_its_place_in_date_arithmetic() {
    // February 1900 ends on Excel's serial 60.
    assert_eq!(number("=EOMONTH(DATE(1900, 1, 1), 1)"), 60.0);
    assert_eq!(number("=DAY(EOMONTH(DATE(1900, 1, 1), 1))"), 29.0);
    assert_eq!(number("=EOMONTH(DATE(1900, 1, 15), 0)"), 31.0);
    // Shifting by no months leaves a serial where it is.
    assert_eq!(number("=EDATE(60, 0)"), 60.0);
    assert_eq!(number("=EDATE(59, 0)"), 59.0);
    // 31 January plus a month is the last day of February 1900.
    assert_eq!(number("=EDATE(31, 1)"), 60.0);
    // Serials 59 and 60 are a day apart, and order is by serial.
    assert_eq!(quantity("=DATEDIF(59, 60, \"D\")").0, 1.0);
    assert_eq!(quantity("=DATEDIF(59, 61, \"D\")").0, 2.0);
    assert_invalid("=DATEDIF(60, 59, \"D\")");
    // Ordinary months are unaffected.
    assert_eq!(
        number("=EOMONTH(DATE(2024, 1, 31), 1)"),
        number("=DATE(2024, 2, 29)")
    );
    assert_eq!(
        number("=EDATE(DATE(2024, 1, 31), 1)"),
        number("=DATE(2024, 2, 29)")
    );
    assert_eq!(
        number("=EDATE(DATE(2023, 3, 31), -1)"),
        number("=DATE(2023, 2, 28)")
    );
}
