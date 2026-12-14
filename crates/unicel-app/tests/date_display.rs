//! Dates display as dates: a date is an Excel serial number with a display
//! format (Excel's model), never a new kind of value.
//!
//! Covered: where a format comes from (date functions, typed ISO dates),
//! how formulas pass it on (a reference, date ± a number or a day-based
//! duration, IF/CHOOSE/IFERROR) and where they drop it (date − date, every
//! other operation, lookups), what typed text is a date and what is not,
//! display and edit text (Excel's 1900 calendar, serial 60, serials a date
//! cannot show), the file, the MCP tools, and the Excel export's number
//! formats read back from the written file by Gnumeric.

// The engine's Excel test helpers, shared with unicel-core's export tests.
#[path = "../../unicel-core/tests/excel_support/mod.rs"]
mod excel_support;

use excel_support::{program_on_path, scratch_dir, Book};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use unicel_app::AppState;
use unicel_core::cell::{Cell, CellValue, NumberFormat};
use unicel_core::cell_input::{parse_cell_entry, CellEntry};
use unicel_core::display::{display_text, edit_text};
use unicel_core::formats::excel::{write_plan, WriteOptions};
use unicel_core::formats::json::WorkbookFile;
use unicel_core::table::CellAddr;
use unicel_core::units::UnitLibrary;
use unicel_core::workbook::Workbook;
use unicel_mcp::{ToolContent, ToolHandler};

// ---- helpers ----------------------------------------------------------------

fn addr(a1: &str) -> CellAddr {
    CellAddr::parse(a1).unwrap()
}

/// A workbook whose first sheet holds `cells`, each typed as a user would.
fn book(cells: &[(&str, &str)]) -> Workbook {
    let library = UnitLibrary::new();
    let mut wb = Workbook::new("Dates");
    for (a1, text) in cells {
        let cell = parse_cell_entry(text, &library).into_cell();
        wb.set_cell(0, addr(a1), cell)
            .unwrap_or_else(|e| panic!("{a1} = {text}: {e}"));
    }
    wb
}

fn cell<'w>(wb: &'w Workbook, a1: &str) -> &'w Cell {
    wb.get_sheet(0)
        .unwrap()
        .get(&addr(a1))
        .unwrap_or_else(|| panic!("no cell {a1}"))
}

/// What the grid shows for a cell (as stored).
fn shown(wb: &Workbook, a1: &str) -> String {
    let c = cell(wb, a1);
    display_text(
        c.value(),
        c.storage_unit().canonical(),
        c.format(),
        &UnitLibrary::new(),
        None,
    )
}

fn format_of(wb: &Workbook, a1: &str) -> NumberFormat {
    cell(wb, a1).format()
}

fn number(wb: &Workbook, a1: &str) -> f64 {
    cell(wb, a1)
        .as_number()
        .unwrap_or_else(|| panic!("{a1} is {:?}", cell(wb, a1).value()))
}

/// 2024-01-31 is serial 45322; 14:30 is 0.6041666...
const JAN_31: f64 = 45_322.0;

// ---- where a format comes from ----------------------------------------------

/// DATE, EDATE and EOMONTH give a date, TIME a time, TODAY a date and NOW a
/// date and time; the number is the serial as before.
#[test]
fn date_functions_mark_their_results() {
    let wb = book(&[
        ("A1", "=DATE(2024, 1, 31)"),
        ("A2", "=EDATE(A1, 1)"),
        ("A3", "=EOMONTH(A1, 1)"),
        ("A4", "=TIME(14, 30, 0)"),
        ("A5", "=TODAY()"),
        ("A6", "=NOW()"),
        ("A7", "=YEAR(A1)"),
        ("A8", "=DAYS(A2, A1)"),
    ]);
    assert_eq!(number(&wb, "A1"), JAN_31);
    assert_eq!(format_of(&wb, "A1"), NumberFormat::Date);
    assert_eq!(shown(&wb, "A1"), "2024-01-31");
    assert_eq!(shown(&wb, "A2"), "2024-02-29");
    assert_eq!(shown(&wb, "A3"), "2024-02-29");
    assert_eq!(format_of(&wb, "A4"), NumberFormat::Time);
    assert_eq!(shown(&wb, "A4"), "14:30:00");
    assert_eq!(format_of(&wb, "A5"), NumberFormat::Date);
    assert_eq!(format_of(&wb, "A6"), NumberFormat::DateTime);
    assert_eq!(shown(&wb, "A6").len(), "2024-01-31 14:30:00".len());
    // Parts of a date and durations are plain numbers.
    assert_eq!(format_of(&wb, "A7"), NumberFormat::General);
    assert_eq!(shown(&wb, "A7"), "2024");
    assert_eq!(format_of(&wb, "A8"), NumberFormat::General);
    assert_eq!(shown(&wb, "A8"), "29 day");
}

/// Typed ISO dates and times are serials with the matching format.
#[test]
fn typed_iso_dates_and_times() {
    let library = UnitLibrary::new();
    let date = |text: &str| match parse_cell_entry(text, &library) {
        CellEntry::Date { serial, format } => (serial, format),
        other => panic!("{text:?} is {other:?}"),
    };
    assert_eq!(date("2024-01-31"), (JAN_31, NumberFormat::Date));
    assert_eq!(date(" 2024-01-31 ").1, NumberFormat::Date);
    let (serial, format) = date("2024-01-31 14:30");
    assert_eq!(format, NumberFormat::DateTime);
    assert!((serial - (JAN_31 + 14.5 / 24.0)).abs() < 1e-9);
    assert_eq!(date("2024-01-31 14:30:00").1, NumberFormat::DateTime);
    assert_eq!(date("14:30").1, NumberFormat::Time);
    let (serial, format) = date("14:30:00");
    assert_eq!(format, NumberFormat::Time);
    assert!((serial - 14.5 / 24.0).abs() < 1e-12);
    assert_eq!(date("1900-02-29"), (60.0, NumberFormat::Date));
    assert_eq!(date("1900-01-01"), (1.0, NumberFormat::Date));
}

/// Nothing but those ISO forms is a date: `1/2` and `3-4` are what they
/// were (text), and a leading apostrophe keeps text as text.
#[test]
fn other_text_is_not_a_date() {
    let library = UnitLibrary::new();
    for text in [
        "1/2",
        "3-4",
        "2024-1-5",
        "31/01/2024",
        "01/31/2024",
        "2024-02-30",
        "2024-13-01",
        "1899-12-31",
        "24:00",
        "7:5",
        "2024-01-31 14",
        "Jan 31 2024",
        "'2024-01-31",
    ] {
        assert!(
            !matches!(parse_cell_entry(text, &library), CellEntry::Date { .. }),
            "{text:?} read as a date"
        );
    }
    assert_eq!(
        parse_cell_entry("'2024-01-31", &library),
        CellEntry::Text("'2024-01-31".to_string())
    );
    assert_eq!(
        parse_cell_entry("3-4", &library),
        CellEntry::Text("3-4".to_string())
    );
    // A plain number is still a General number.
    assert!(matches!(
        parse_cell_entry("45322", &library),
        CellEntry::Number { value, .. } if value == JAN_31
    ));
}

// ---- how formulas pass a format on ---------------------------------------------

/// A formula that is just a reference to a date cell is a date, on its
/// own sheet, on another sheet and through a name.
#[test]
fn a_reference_to_a_date_is_a_date() {
    let library = UnitLibrary::new();
    let mut wb = book(&[("A1", "2024-01-31"), ("A2", "=A1"), ("A3", "14:30")]);
    let other = wb.add_sheet_with_name("Other").unwrap();
    wb.set_named_range("start", 0, addr("A1")).unwrap();
    for (a1, formula) in [("A1", "=Sheet1!A1"), ("A2", "=start"), ("A3", "=Sheet1!A3")] {
        wb.set_cell(other, addr(a1), Cell::with_formula(formula))
            .unwrap();
    }
    wb.set_cell(0, addr("A9"), parse_cell_entry("=A3", &library).into_cell())
        .unwrap();
    assert_eq!(format_of(&wb, "A2"), NumberFormat::Date);
    assert_eq!(shown(&wb, "A2"), "2024-01-31");
    assert_eq!(shown(&wb, "A9"), "14:30:00");
    let on_other = |a1: &str| {
        wb.get_sheet(other)
            .unwrap()
            .get(&addr(a1))
            .unwrap()
            .format()
    };
    assert_eq!(on_other("A1"), NumberFormat::Date);
    assert_eq!(on_other("A2"), NumberFormat::Date);
    assert_eq!(on_other("A3"), NumberFormat::Time);
}

/// A date plus or minus a plain number is a date; so is a plain number
/// plus a date.
#[test]
fn a_date_plus_or_minus_a_number_is_a_date() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("B1", "=A1+1"),
        ("B2", "=1+A1"),
        ("B3", "=A1-31"),
        ("B4", "=A1+0.25"),
        ("B5", "=DATE(2024, 1, 31) + 7"),
        ("B6", "=A1+(2*3)"),
    ]);
    assert_eq!(shown(&wb, "B1"), "2024-02-01");
    assert_eq!(shown(&wb, "B2"), "2024-02-01");
    assert_eq!(shown(&wb, "B3"), "2023-12-31");
    assert_eq!(shown(&wb, "B4"), "2024-01-31"); // the date part
    assert_eq!(number(&wb, "B4"), JAN_31 + 0.25);
    assert_eq!(shown(&wb, "B5"), "2024-02-07");
    assert_eq!(shown(&wb, "B6"), "2024-02-06");
    for a1 in ["B1", "B2", "B3", "B4", "B5", "B6"] {
        assert_eq!(format_of(&wb, a1), NumberFormat::Date, "{a1}");
        assert!(cell(&wb, a1).warning().is_none(), "{a1}");
    }
}

/// A date plus or minus a day-based duration (seconds to days, as DAYS
/// returns) moves the date, converting the duration to days, with no
/// warning. A month or a year is not a fixed number of days: that addition
/// fails soft as before and is not a date.
#[test]
fn a_date_plus_or_minus_a_day_based_duration_is_a_date() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("A2", "2024-03-01"),
        ("B1", "=A1 + 3 day"),
        ("B2", "=A1 - 12 hr"),
        ("B3", "=2 day + A1"),
        ("B4", "=A1 + DAYS(A2, A1)"),
        ("B5", "=A1 + 90 min"),
        ("B6", "=A1 + 1 month"),
    ]);
    assert_eq!(number(&wb, "B1"), JAN_31 + 3.0);
    assert_eq!(shown(&wb, "B1"), "2024-02-03");
    assert_eq!(number(&wb, "B2"), JAN_31 - 0.5);
    assert_eq!(shown(&wb, "B2"), "2024-01-30");
    assert_eq!(shown(&wb, "B3"), "2024-02-02");
    assert_eq!(shown(&wb, "B4"), "2024-03-01");
    assert!((number(&wb, "B5") - (JAN_31 + 1.5 / 24.0)).abs() < 1e-9);
    for a1 in ["B1", "B2", "B3", "B4", "B5"] {
        assert_eq!(format_of(&wb, a1), NumberFormat::Date, "{a1}");
        assert!(cell(&wb, a1).storage_unit().is_dimensionless(), "{a1}");
        assert!(cell(&wb, a1).warning().is_none(), "{a1}");
    }
    assert_eq!(format_of(&wb, "B6"), NumberFormat::General);
    assert!(cell(&wb, "B6").warning().is_some());
}

/// A date plus a time of day is a date and time (Excel shows
/// `DATE(...)+TIME(...)` with both); a time plus a time is a time.
#[test]
fn a_date_plus_a_time_is_a_date_and_time() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("A2", "14:30"),
        ("B1", "=A1+A2"),
        ("B2", "=A2+A1"),
        ("B3", "=A2+TIME(1, 0, 0)"),
        ("B4", "=A1-A2"),
        ("B5", "=A2-A2"),
    ]);
    assert_eq!(shown(&wb, "B1"), "2024-01-31 14:30:00");
    assert_eq!(shown(&wb, "B2"), "2024-01-31 14:30:00");
    assert_eq!(shown(&wb, "B3"), "15:30:00");
    assert_eq!(shown(&wb, "B4"), "2024-01-30 09:30:00");
    assert_eq!(format_of(&wb, "B5"), NumberFormat::General);
}

/// A date minus a date is a plain number of days (as before), not a date.
#[test]
fn a_date_minus_a_date_is_a_number() {
    let wb = book(&[("A1", "2024-01-31"), ("A2", "2024-03-01"), ("B1", "=A2-A1")]);
    assert_eq!(number(&wb, "B1"), 30.0);
    assert_eq!(format_of(&wb, "B1"), NumberFormat::General);
    assert_eq!(shown(&wb, "B1"), "30");
    assert!(cell(&wb, "B1").storage_unit().is_dimensionless());
}

/// Every other operation drops the format.
#[test]
fn other_arithmetic_drops_the_format() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("A2", "2024-03-01"),
        ("B1", "=A1*2"),
        ("B2", "=A1/2"),
        ("B3", "=-A1"),
        ("B4", "=A1+A2"),
        ("B5", "=ROUND(A1, 0)"),
        ("B6", "=MAX(A1, A2)"),
        ("B7", "=A1^1"),
        ("B8", "=A1 + 5 m"),
    ]);
    for a1 in ["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8"] {
        assert_eq!(format_of(&wb, a1), NumberFormat::General, "{a1}");
    }
    assert_eq!(shown(&wb, "B1"), "90644");
}

/// IF, IFS, CHOOSE and IFERROR return the chosen argument's value with its
/// format; a lookup returns the found cell's number without it (General).
#[test]
fn choosing_functions_keep_the_format_and_lookups_do_not() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("A2", "2024-03-01"),
        ("C1", "x"),
        ("C2", "y"),
        ("B1", "=IF(TRUE, A1, 0)"),
        ("B2", "=CHOOSE(2, A1, A2)"),
        ("B3", "=IFERROR(A1, 0)"),
        ("B4", "=IFS(FALSE, 1, TRUE, A2)"),
        ("B5", "=INDEX(A1:A2, 2)"),
        ("B6", "=XLOOKUP(\"y\", C1:C2, A1:A2)"),
    ]);
    assert_eq!(shown(&wb, "B1"), "2024-01-31");
    assert_eq!(shown(&wb, "B2"), "2024-03-01");
    assert_eq!(shown(&wb, "B3"), "2024-01-31");
    assert_eq!(shown(&wb, "B4"), "2024-03-01");
    assert_eq!(format_of(&wb, "B5"), NumberFormat::General);
    assert_eq!(shown(&wb, "B5"), "45352");
    assert_eq!(format_of(&wb, "B6"), NumberFormat::General);
}

// ---- display and edit text ------------------------------------------------------

/// Date cells show ISO text, the editor starts with the same text, and
/// committing it unchanged gives back the same cell.
#[test]
fn display_and_edit_text_round_trip_through_the_editor() {
    let library = UnitLibrary::new();
    for (typed, display) in [
        ("2024-01-31", "2024-01-31"),
        ("2024-01-31 14:30", "2024-01-31 14:30:00"),
        ("2024-01-31 14:30:05", "2024-01-31 14:30:05"),
        ("14:30", "14:30:00"),
        ("09:05:59", "09:05:59"),
        ("1900-02-29", "1900-02-29"),
        ("1900-01-01", "1900-01-01"),
        ("9999-12-31", "9999-12-31"),
    ] {
        let c = parse_cell_entry(typed, &library).into_cell();
        let text = display_text(
            c.value(),
            c.storage_unit().canonical(),
            c.format(),
            &library,
            None,
        );
        assert_eq!(text, display, "{typed}");
        assert_eq!(edit_text(&c), display, "{typed}");
        assert_eq!(
            parse_cell_entry(&edit_text(&c), &library).into_cell(),
            c,
            "{typed} reads back"
        );
    }

    let state = AppState::default();
    state.create_workbook("t".into()).unwrap();
    let data = state
        .set_cell(None, "A1".into(), "2024-01-31".into(), None)
        .unwrap();
    assert_eq!(data.display_text, "2024-01-31");
    assert_eq!(data.edit_text, "2024-01-31");
    let data = state
        .set_cell(None, "A2".into(), "=A1+1".into(), None)
        .unwrap();
    assert_eq!(data.display_text, "2024-02-01");
    assert_eq!(data.edit_text, "=A1+1");
    let shown: HashMap<String, String> = state
        .get_sheet_cells(None)
        .unwrap()
        .into_iter()
        .map(|(a, d)| (a, d.display_text))
        .collect();
    assert_eq!(shown["A1"], "2024-01-31");
    assert_eq!(shown["A2"], "2024-02-01");
}

/// Serials before 1900-03-01 follow Excel's calendar (D26): serial 60 is
/// the fictitious 1900-02-29.
#[test]
fn serials_before_march_1900_follow_excels_calendar() {
    let wb = book(&[
        ("A1", "=DATE(1900, 2, 29)"),
        ("A2", "=DATE(1900, 1, 1)"),
        ("A3", "=DATE(1900, 3, 1)"),
        ("A4", "=DATE(1900, 2, 28) + 1"),
    ]);
    assert_eq!(number(&wb, "A1"), 60.0);
    assert_eq!(shown(&wb, "A1"), "1900-02-29");
    assert_eq!(shown(&wb, "A2"), "1900-01-01");
    assert_eq!(number(&wb, "A3"), 61.0);
    assert_eq!(shown(&wb, "A3"), "1900-03-01");
    assert_eq!(shown(&wb, "A4"), "1900-02-29");
}

/// A serial a date format cannot show (negative, before 1900-01-01, beyond
/// 9999-12-31) is shown as the number, and so is a date format on a value
/// with a unit other than a day-based duration.
#[test]
fn a_serial_a_date_cannot_show_is_shown_as_a_number() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("B1", "=A1 - 50000"),
        ("B2", "=A1 + 10000000"),
        ("B3", "=A1 - 45321.5"),
    ]);
    assert_eq!(format_of(&wb, "B1"), NumberFormat::Date);
    assert_eq!(shown(&wb, "B1"), "-4678");
    assert_eq!(edit_text(cell(&wb, "B1")), "=A1 - 50000");
    assert_eq!(shown(&wb, "B2"), "10045322");
    assert_eq!(shown(&wb, "B3"), "0.5");

    let library = UnitLibrary::new();
    let show = |value: f64, unit: &str, format: NumberFormat| {
        display_text(&CellValue::Number(value), unit, format, &library, None)
    };
    assert_eq!(show(JAN_31, "m", NumberFormat::Date), "45322 m");
    assert_eq!(show(2.0, "month", NumberFormat::Date), "2 month");
    // A day-based duration is a serial in days.
    assert_eq!(show(2.0, "day", NumberFormat::Date), "1900-01-02");
    assert_eq!(
        show(36.0, "hr", NumberFormat::DateTime),
        "1900-01-01 12:00:00"
    );
    assert_eq!(show(-1.0, "", NumberFormat::Time), "-1");
    assert_eq!(show(0.75, "", NumberFormat::Time), "18:00:00");
    assert_eq!(show(JAN_31, "", NumberFormat::General), "45322");

    // A typed number over a date cell is a General number.
    let mut typed = Cell::new(-3.0, unicel_core::units::Unit::dimensionless());
    typed.set_format(NumberFormat::Date);
    assert_eq!(edit_text(&typed), "-3");
}

// ---- file, MCP and export -------------------------------------------------------

/// The format is saved with the cell (absent for General) and loads back;
/// a file without formats loads as General numbers.
#[test]
fn formats_round_trip_through_the_file() {
    let wb = book(&[
        ("A1", "2024-01-31"),
        ("A2", "2024-01-31 14:30"),
        ("A3", "14:30"),
        ("A4", "=A1+1"),
        ("A5", "42"),
    ]);
    let json_text = WorkbookFile::from_workbook(&wb).to_json().unwrap();
    let raw: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    let cells = &raw["workbook"]["sheets"][0]["cells"];
    assert_eq!(raw["version"], "1.1");
    assert_eq!(cells["A1"]["format"], "date");
    assert_eq!(cells["A2"]["format"], "datetime");
    assert_eq!(cells["A3"]["format"], "time");
    assert_eq!(cells["A4"]["format"], "date");
    assert!(
        cells["A5"].get("format").is_none(),
        "General is not written"
    );
    assert_eq!(
        cells["A1"]["value"],
        json!({"type": "Number", "value": JAN_31})
    );

    let (loaded, warnings) = WorkbookFile::from_json(&json_text)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    for (a1, display) in [
        ("A1", "2024-01-31"),
        ("A2", "2024-01-31 14:30:00"),
        ("A3", "14:30:00"),
        ("A4", "2024-02-01"),
        ("A5", "42"),
    ] {
        assert_eq!(shown(&loaded, a1), display, "{a1}");
        assert_eq!(format_of(&loaded, a1), format_of(&wb, a1), "{a1}");
    }

    // Through the commands, with a real file.
    let dir = scratch_dir("date-file");
    let path = dir.join("dates.usheet").to_string_lossy().into_owned();
    let state = AppState::default();
    state.create_workbook("t".into()).unwrap();
    state
        .set_cell(None, "A1".into(), "2024-01-31".into(), None)
        .unwrap();
    state
        .set_cell(None, "A2".into(), "=A1 + 3 day".into(), None)
        .unwrap();
    state.save_workbook(path.clone()).unwrap();
    let other = AppState::default();
    other.load_workbook(path).unwrap();
    let shown: HashMap<String, (String, String)> = other
        .get_sheet_cells(None)
        .unwrap()
        .into_iter()
        .map(|(a, d)| (a, (d.display_text, d.edit_text)))
        .collect();
    assert_eq!(shown["A1"], ("2024-01-31".into(), "2024-01-31".into()));
    assert_eq!(shown["A2"], ("2024-02-03".into(), "=A1 + 3 day".into()));
    let _ = std::fs::remove_dir_all(dir);
}

/// MCP read tools give a date's serial, its display text and its ISO form;
/// `write_cell` reads ISO text as a date.
#[test]
fn mcp_reads_dates_with_their_iso_form() {
    let workbook = Arc::new(Mutex::new(Workbook::new("t")));
    let handler = ToolHandler::new(Arc::clone(&workbook), Arc::new(UnitLibrary::new()));
    let call = |tool: &str, args: serde_json::Value| -> serde_json::Value {
        let args: HashMap<String, serde_json::Value> = serde_json::from_value(args).unwrap();
        let result = handler.handle_tool_call(tool, Some(args));
        let ToolContent::Text { text } = &result.content[0] else {
            panic!("{tool}: not text");
        };
        assert_eq!(result.is_error, Some(false), "{tool}: {text}");
        serde_json::from_str(text).unwrap_or(json!(text))
    };
    call(
        "write_cell",
        json!({"cell_ref": "A1", "value": "2024-01-31"}),
    );
    call(
        "write_cell",
        json!({"cell_ref": "A2", "value": "=A1 + 0.5"}),
    );
    call("write_cell", json!({"cell_ref": "A3", "value": 5}));
    let a1 = call("read_cell", json!({"cell_ref": "A1"}));
    assert_eq!(a1["value"], json!(JAN_31));
    assert_eq!(a1["display_text"], "2024-01-31");
    assert_eq!(a1["iso"], "2024-01-31");
    assert_eq!(a1["format"], "date");
    let a2 = call("read_cell", json!({"cell_ref": "A2"}));
    assert_eq!(a2["iso"], "2024-01-31");
    let a3 = call("read_cell", json!({"cell_ref": "A3"}));
    assert_eq!(a3["display_text"], "5");
    assert!(a3.get("iso").is_none());
    let range = call("read_range", json!({"range": "A1:A2"}));
    assert!(
        range.to_string().contains("\"iso\":\"2024-01-31\""),
        "{range}"
    );
}

/// The export plan carries each cell's format, and the written xlsx shows
/// dates as dates: Gnumeric, reading the file with its number formats,
/// shows the ISO text (its raw values stay serials, which the
/// recalculation tests compare).
#[test]
fn the_export_writes_excel_date_formats() {
    let mut book = Book::new();
    book.num("A1", JAN_31, "");
    book.formula("A2", "=DATE(2024, 1, 31)")
        .formula("A3", "=A2 + 1")
        .formula("A4", "=TIME(14, 30, 0)")
        .formula("A5", "=A2 + TIME(14, 30, 0)")
        .formula("A6", "=A3 - A2");
    let library = UnitLibrary::new();
    for (a1, text) in [
        ("B1", "2024-01-31"),
        ("B2", "2024-01-31 14:30"),
        ("B3", "14:30"),
    ] {
        let cell = parse_cell_entry(text, &library).into_cell();
        book.workbook.set_cell(0, addr(a1), cell).unwrap();
    }
    let plan = book.plan();
    let planned = |a1: &str| plan.sheets[0].cell(a1).unwrap();
    assert_eq!(planned("A1").format, NumberFormat::General);
    assert_eq!(planned("A2").format, NumberFormat::Date);
    assert_eq!(planned("A3").format, NumberFormat::Date);
    assert_eq!(planned("A4").format, NumberFormat::Time);
    assert_eq!(planned("A5").format, NumberFormat::DateTime); // a date plus a time
    assert_eq!(planned("A6").format, NumberFormat::General);
    assert_eq!(planned("B1").format, NumberFormat::Date);
    assert_eq!(planned("B2").format, NumberFormat::DateTime);
    assert_eq!(planned("B3").format, NumberFormat::Time);
    // Values and formulas are unchanged: the serials, and the formulas.
    assert_eq!(planned("A3").excel_formula(), Some("A2+1"));

    let Some(ssconvert) = program_on_path("ssconvert") else {
        println!("NOTICE: ssconvert is not on PATH; skipping the read-back of the xlsx");
        return;
    };
    let dir = scratch_dir("date-formats");
    let xlsx = dir.join("dates.xlsx");
    write_plan(&plan, &xlsx, WriteOptions::default()).unwrap();
    let formatted = gnumeric_csv(&ssconvert, &xlsx, "preserve");
    let raw = gnumeric_csv(&ssconvert, &xlsx, "raw");
    // Unicel column A is Excel column A, column B is Excel column C.
    let at = |rows: &[Vec<String>], row: usize, col: usize| rows[row][col].clone();
    assert_eq!(at(&formatted, 0, 0), "45322"); // General
    assert_eq!(at(&formatted, 1, 0), "2024-01-31");
    assert_eq!(at(&formatted, 2, 0), "2024-02-01");
    assert_eq!(at(&formatted, 3, 0), "14:30:00");
    assert_eq!(at(&formatted, 4, 0), "2024-01-31 14:30:00");
    assert_eq!(at(&formatted, 5, 0), "1");
    assert_eq!(at(&formatted, 0, 2), "2024-01-31");
    assert_eq!(at(&formatted, 1, 2), "2024-01-31 14:30:00");
    assert_eq!(at(&formatted, 2, 2), "14:30:00");
    assert_eq!(at(&raw, 1, 0), "45322");
    assert_eq!(at(&raw, 0, 2), "45322");
    let _ = std::fs::remove_dir_all(dir);
}

/// The first sheet of an xlsx as Gnumeric writes it to CSV, with values
/// `raw` or as their number formats show them (`preserve`).
fn gnumeric_csv(ssconvert: &Path, xlsx: &Path, format: &str) -> Vec<Vec<String>> {
    let out = xlsx.with_extension(format!("{format}.csv"));
    let output = Command::new(ssconvert)
        .args([
            "--recalc",
            "--export-type=Gnumeric_stf:stf_assistant",
            "-O",
            &format!("sheet=Sheet1 separator=, format={format} quoting-mode=auto"),
        ])
        .arg(xlsx)
        .arg(&out)
        .env_remove("DISPLAY")
        .output()
        .expect("run ssconvert");
    assert!(output.status.success(), "ssconvert failed: {output:?}");
    excel_support::parse_csv(&std::fs::read_to_string(&out).unwrap())
}
