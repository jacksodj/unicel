//! Booleans: `TRUE` and `FALSE` are values of their own, as in Excel.
//!
//! Each test is one rule of the boolean model, with the Excel behaviour it
//! follows: literals and tests give booleans; conditions accept booleans and
//! numbers; arithmetic reads a boolean as 1 or 0; aggregates skip booleans
//! in references but count one typed directly; booleans sort above numbers
//! and text; type tests, text functions, lookups and criteria tell a boolean
//! from a number. Then the layers around the engine: typed input, display,
//! the file, undo and redo, other sheets and the MCP tools.

use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use unicel_lib::commands::workbook::{
    create_workbook_impl, get_sheet_cells_impl, load_workbook_impl, redo_impl, save_workbook_impl,
    set_cell_impl, undo_impl, AppState, CellValueData,
};
use unicel_lib::core::cell::{Cell, CellValue, NumberFormat};
use unicel_lib::core::cell_input::{parse_cell_entry, CellEntry};
use unicel_lib::core::display::{display_text, edit_text};
use unicel_lib::core::formula::{parse_formula, EvalError, EvalResult, EvalValue};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::UnitLibrary;
use unicel_lib::core::workbook::Workbook;
use unicel_lib::formats::json::WorkbookFile;
use unicel_lib::mcp::{ToolContent, ToolHandler};

// ---- helpers ----------------------------------------------------------------

fn addr(a1: &str) -> CellAddr {
    CellAddr::parse(a1).unwrap()
}

/// A workbook whose first sheet holds `cells`, each typed as a user would.
fn book(cells: &[(&str, &str)]) -> Workbook {
    let library = UnitLibrary::new();
    let mut wb = Workbook::new("Booleans");
    for (a1, text) in cells {
        let cell = parse_cell_entry(text, &library).into_cell();
        wb.set_cell(0, addr(a1), cell)
            .unwrap_or_else(|e| panic!("{a1} = {text}: {e}"));
    }
    wb
}

fn eval(wb: &Workbook, formula: &str) -> Result<EvalResult, EvalError> {
    let expr = parse_formula(formula).unwrap_or_else(|e| panic!("{formula}: {e}"));
    wb.evaluate_expr(0, &expr)
}

fn value(wb: &Workbook, formula: &str) -> EvalValue {
    eval(wb, formula)
        .unwrap_or_else(|e| panic!("{formula} failed: {e}"))
        .value
}

fn boolean(wb: &Workbook, formula: &str) -> bool {
    match value(wb, formula) {
        EvalValue::Boolean(b) => b,
        other => panic!("{formula} gave {other:?}, not a boolean"),
    }
}

fn number(wb: &Workbook, formula: &str) -> f64 {
    match value(wb, formula) {
        EvalValue::Number(n) => n,
        other => panic!("{formula} gave {other:?}, not a number"),
    }
}

fn text(wb: &Workbook, formula: &str) -> String {
    match value(wb, formula) {
        EvalValue::Text(t) => t,
        other => panic!("{formula} gave {other:?}, not text"),
    }
}

fn fails(wb: &Workbook, formula: &str) -> bool {
    eval(wb, formula).is_err()
}

/// Cells used by the rules below: booleans typed in A1:A2, numbers in B,
/// text in C, and a range mixing them in D1:D4.
fn sample() -> Workbook {
    book(&[
        ("A1", "TRUE"),
        ("A2", "FALSE"),
        ("B1", "1"),
        ("B2", "5"),
        ("B3", "1 m"),
        ("B4", "50 cm"),
        ("C1", "apple"),
        ("C2", "TRUE story"),
        ("D1", "TRUE"),
        ("D2", "2"),
        ("D3", "FALSE"),
        ("D4", "3"),
    ])
}

// ---- evaluation -------------------------------------------------------------

/// Excel: `TRUE`, `FALSE`, `TRUE()` and `FALSE()` are logical values.
#[test]
fn literals_and_the_true_and_false_functions_are_booleans() {
    let wb = sample();
    assert!(boolean(&wb, "=TRUE"));
    assert!(!boolean(&wb, "=FALSE"));
    assert!(boolean(&wb, "=TRUE()"));
    assert!(!boolean(&wb, "=FALSE()"));
    assert!(eval(&wb, "=TRUE").unwrap().unit.is_dimensionless());
}

/// Excel: comparisons return logical values. Unicel converts units first
/// and refuses to compare different dimensions, as before.
#[test]
fn comparisons_give_booleans_and_still_convert_units() {
    let wb = sample();
    assert!(boolean(&wb, "=B2>B1"));
    assert!(!boolean(&wb, "=B2<B1"));
    assert!(boolean(&wb, "=B1=1"));
    assert!(boolean(&wb, "=1m>50cm"));
    assert!(boolean(&wb, "=B3>B4"));
    assert!(boolean(&wb, "=B3=100cm"));
    assert!(boolean(&wb, "=GT(B3, B4)"));
    assert!(matches!(
        eval(&wb, "=1m>1s"),
        Err(EvalError::IncompatibleUnits { .. })
    ));
}

/// Excel: AND, OR, NOT and XOR return logical values and take logical
/// values or numbers (non-zero is TRUE); text given directly is #VALUE!.
#[test]
fn logical_functions_take_booleans_and_numbers() {
    let wb = sample();
    assert!(boolean(&wb, "=AND(TRUE, 1, 2>1)"));
    assert!(!boolean(&wb, "=AND(A1, A2)"));
    assert!(boolean(&wb, "=OR(A2, 0, 5)"));
    assert!(!boolean(&wb, "=NOT(A1)"));
    assert!(boolean(&wb, "=NOT(0)"));
    assert!(boolean(&wb, "=XOR(TRUE, FALSE, 0)"));
    assert!(!boolean(&wb, "=XOR(A1, B1)"));
    assert!(fails(&wb, "=AND(\"x\")"));
    assert!(fails(&wb, "=NOT(\"x\")"));
}

/// Excel: in a reference, AND, OR and XOR read the booleans and numbers and
/// skip text and blanks; with nothing to test they are #VALUE!. Every
/// argument is evaluated, so an error anywhere is the result.
#[test]
fn logical_functions_read_ranges_as_excel_does() {
    let wb = sample();
    // D1:D4 is TRUE, 2, FALSE, 3.
    assert!(!boolean(&wb, "=AND(D1:D4)"));
    assert!(boolean(&wb, "=OR(D1:D4)"));
    assert!(boolean(&wb, "=XOR(D1:D4)")); // TRUE, 2 and 3 are true: odd
    assert!(boolean(&wb, "=AND(A1, C1)")); // a text cell is skipped
    assert!(boolean(&wb, "=AND(B1:C2)"));
    assert!(fails(&wb, "=AND(C1:C2)")); // only text
    assert!(fails(&wb, "=OR(Z1:Z9)")); // only blanks
    assert!(fails(&wb, "=AND(FALSE, 1/0)"));
}

/// Excel: IF and IFS take a logical value or a number as the condition;
/// IF without value_if_false returns FALSE.
#[test]
fn conditions_take_booleans_and_numbers() {
    let wb = sample();
    assert_eq!(number(&wb, "=IF(A1, 1, 2)"), 1.0);
    assert_eq!(number(&wb, "=IF(A2, 1, 2)"), 2.0);
    assert_eq!(number(&wb, "=IF(B2, 1, 2)"), 1.0);
    assert_eq!(number(&wb, "=IF(0, 1, 2)"), 2.0);
    assert!(!boolean(&wb, "=IF(A2, 1)"));
    assert_eq!(text(&wb, "=IFS(A2, \"a\", B1>0, \"b\")"), "b");
    assert!(fails(&wb, "=IF(\"yes\", 1, 2)"));
    // A branch that is a boolean comes back as one.
    assert!(boolean(&wb, "=IF(A1, A1, 0)"));
}

/// Excel: in arithmetic TRUE is 1 and FALSE is 0, with no unit.
#[test]
fn arithmetic_reads_a_boolean_as_one_or_zero() {
    let wb = sample();
    assert_eq!(number(&wb, "=TRUE+1"), 2.0);
    assert_eq!(number(&wb, "=A1+A1"), 2.0);
    assert_eq!(number(&wb, "=(B2>B1)*5"), 5.0);
    assert_eq!(number(&wb, "=-TRUE"), -1.0);
    assert_eq!(number(&wb, "=FALSE/2"), 0.0);
    assert_eq!(number(&wb, "=2^TRUE"), 2.0);
    assert!(eval(&wb, "=1/FALSE").is_err_and(|e| matches!(e, EvalError::DivisionByZero)));
    let scaled = eval(&wb, "=A1*5m").unwrap();
    assert_eq!(scaled.as_number(), Some(5.0));
    assert_eq!(scaled.unit.canonical(), "m");
    assert!(eval(&wb, "=TRUE+TRUE").unwrap().unit.is_dimensionless());
    // A function that wants one number reads a boolean as 1 or 0.
    assert_eq!(number(&wb, "=ABS(-TRUE)"), 1.0);
    assert_eq!(number(&wb, "=ROUND(TRUE, 0)"), 1.0);
}

/// Excel orders values numbers < text < logical values, FALSE < TRUE: a
/// boolean is greater than any number, and `TRUE = 1` is FALSE.
#[test]
fn booleans_sort_above_numbers_and_text() {
    let wb = sample();
    assert!(boolean(&wb, "=TRUE>5"));
    assert!(boolean(&wb, "=FALSE>5"));
    assert!(boolean(&wb, "=FALSE>1000000"));
    assert!(!boolean(&wb, "=TRUE=1"));
    assert!(!boolean(&wb, "=FALSE=0"));
    assert!(boolean(&wb, "=TRUE<>1"));
    assert!(boolean(&wb, "=5<TRUE"));
    assert!(boolean(&wb, "=TRUE>\"zzz\""));
    assert!(boolean(&wb, "=\"a\"<FALSE"));
    assert!(boolean(&wb, "=FALSE<TRUE"));
    assert!(boolean(&wb, "=A1=TRUE"));
    assert!(boolean(&wb, "=TRUE>5m")); // a boolean has no unit to compare
    assert!(!boolean(&wb, "=EQ(TRUE, 1)"));
    // SWITCH matches a boolean only with a boolean.
    assert_eq!(
        text(&wb, "=SWITCH(TRUE, 1, \"one\", TRUE, \"true\")"),
        "true"
    );
}

/// Excel: SUM, AVERAGE, MIN, MAX and COUNT skip logical values in a range
/// or a reference, but count one typed directly into the argument list.
#[test]
fn aggregates_skip_booleans_in_references_and_count_them_typed_directly() {
    let wb = sample();
    // D1:D4 is TRUE, 2, FALSE, 3: only 2 and 3 are numbers.
    assert_eq!(number(&wb, "=SUM(D1:D4)"), 5.0);
    assert_eq!(number(&wb, "=AVERAGE(D1:D4)"), 2.5);
    assert_eq!(number(&wb, "=MIN(D1:D4)"), 2.0);
    assert_eq!(number(&wb, "=MAX(D1:D4)"), 3.0);
    assert_eq!(number(&wb, "=COUNT(D1:D4)"), 2.0);
    // A single cell reference is a reference too.
    assert_eq!(number(&wb, "=SUM(A1, B2)"), 5.0);
    assert_eq!(number(&wb, "=COUNT(A1)"), 0.0);
    // Typed directly: counted as 1 or 0.
    assert_eq!(number(&wb, "=SUM(TRUE, 2)"), 3.0);
    assert_eq!(number(&wb, "=SUM(B2>B1, B2>B1)"), 2.0);
    assert_eq!(number(&wb, "=AVERAGE(TRUE, FALSE)"), 0.5);
    assert_eq!(number(&wb, "=MIN(TRUE, 5)"), 1.0);
    assert_eq!(number(&wb, "=MAX(FALSE, -1)"), 0.0);
    assert_eq!(number(&wb, "=COUNT(TRUE, FALSE, \"x\")"), 2.0);
    assert_eq!(number(&wb, "=PRODUCT(TRUE, 7)"), 7.0);
}

/// Excel: COUNTA counts logical values; COUNTBLANK does not.
#[test]
fn counta_counts_booleans_and_countblank_does_not() {
    let wb = sample();
    assert_eq!(number(&wb, "=COUNTA(D1:D4)"), 4.0);
    assert_eq!(number(&wb, "=COUNTA(A1, TRUE)"), 2.0);
    assert_eq!(number(&wb, "=COUNTBLANK(A1:A3)"), 1.0);
}

/// Excel: ISLOGICAL is TRUE for a logical value; ISNUMBER and ISTEXT are
/// FALSE for one; N(TRUE) is 1; ISEVEN(TRUE) is #VALUE!.
#[test]
fn type_tests_tell_a_boolean_from_a_number() {
    let wb = sample();
    assert!(boolean(&wb, "=ISLOGICAL(TRUE)"));
    assert!(boolean(&wb, "=ISLOGICAL(A2)"));
    assert!(boolean(&wb, "=ISLOGICAL(B1>0)"));
    assert!(!boolean(&wb, "=ISLOGICAL(1)"));
    assert!(!boolean(&wb, "=ISLOGICAL(\"TRUE\")"));
    assert!(!boolean(&wb, "=ISLOGICAL(Z9)"));
    assert!(!boolean(&wb, "=ISNUMBER(TRUE)"));
    assert!(!boolean(&wb, "=ISNUMBER(A1)"));
    assert!(!boolean(&wb, "=ISTEXT(TRUE)"));
    assert_eq!(number(&wb, "=N(TRUE)"), 1.0);
    assert_eq!(number(&wb, "=N(A2)"), 0.0);
    assert!(fails(&wb, "=ISEVEN(TRUE)"));
}

/// Excel: text functions see a logical value as the text "TRUE" or "FALSE".
#[test]
fn text_functions_see_true_and_false() {
    let wb = sample();
    assert_eq!(number(&wb, "=LEN(TRUE)"), 4.0);
    assert_eq!(number(&wb, "=LEN(A2)"), 5.0);
    assert_eq!(text(&wb, "=\"x\"&TRUE"), "xTRUE");
    assert_eq!(text(&wb, "=A2&\"!\""), "FALSE!");
    assert_eq!(text(&wb, "=LOWER(A1)"), "true");
    assert_eq!(text(&wb, "=CONCAT(D1:D2)"), "TRUE2");
    assert_eq!(text(&wb, "=TEXTJOIN(\",\", TRUE, D1:D4)"), "TRUE,2,FALSE,3");
    assert_eq!(text(&wb, "=TEXT(TRUE, \"0.00\")"), "TRUE");
    assert!(boolean(&wb, "=EXACT(TRUE, \"TRUE\")"));
    assert!(!boolean(&wb, "=EXACT(TRUE, 1)"));
    assert_eq!(number(&wb, "=FIND(\"U\", TRUE)"), 3.0);
}

/// Excel: a lookup matches a logical value only with a logical value.
#[test]
fn lookups_match_a_boolean_only_with_a_boolean() {
    let wb = book(&[
        ("A1", "1"),
        ("A2", "TRUE"),
        ("A3", "0"),
        ("A4", "FALSE"),
        ("B1", "one"),
        ("B2", "yes"),
        ("B3", "zero"),
        ("B4", "no"),
    ]);
    assert_eq!(number(&wb, "=MATCH(TRUE, A1:A4, 0)"), 2.0);
    assert_eq!(number(&wb, "=MATCH(FALSE, A1:A4, 0)"), 4.0);
    assert_eq!(number(&wb, "=MATCH(1, A1:A4, 0)"), 1.0);
    assert_eq!(text(&wb, "=VLOOKUP(TRUE, A1:B4, 2, FALSE)"), "yes");
    assert_eq!(text(&wb, "=VLOOKUP(0, A1:B4, 2, FALSE)"), "zero");
    assert_eq!(text(&wb, "=XLOOKUP(FALSE, A1:A4, B1:B4)"), "no");
    // A found boolean comes back as a boolean.
    assert!(boolean(&wb, "=INDEX(A1:A4, 2)"));
    let only_numbers = book(&[("A1", "1"), ("A2", "0")]);
    assert!(matches!(
        eval(&only_numbers, "=MATCH(TRUE, A1:A2, 0)"),
        Err(EvalError::NotAvailable(_))
    ));
}

/// Excel: a criterion TRUE or "TRUE" selects logical cells; 1 does not
/// select TRUE; booleans are never summed.
#[test]
fn criteria_select_booleans_by_boolean() {
    let wb = sample();
    // D1:D4 is TRUE, 2, FALSE, 3; A1:A2 is TRUE, FALSE.
    assert_eq!(number(&wb, "=COUNTIF(D1:D4, TRUE)"), 1.0);
    assert_eq!(number(&wb, "=COUNTIF(D1:D4, \"TRUE\")"), 1.0);
    assert_eq!(number(&wb, "=COUNTIF(D1:D4, \"false\")"), 1.0);
    assert_eq!(number(&wb, "=COUNTIF(D1:D4, \"<>TRUE\")"), 3.0);
    assert_eq!(number(&wb, "=COUNTIF(A1:A2, 1)"), 0.0);
    assert_eq!(number(&wb, "=COUNTIF(A1:B2, A1)"), 1.0);
    assert_eq!(number(&wb, "=SUMIF(D1:D4, \"<>FALSE\")"), 5.0);
    assert_eq!(number(&wb, "=SUMIF(A1:A2, TRUE, B1:B2)"), 1.0);
}

/// Excel: date functions read a logical value as the serial 1 or 0.
#[test]
fn date_functions_read_a_boolean_as_a_serial() {
    let wb = sample();
    assert_eq!(number(&wb, "=YEAR(TRUE)"), 1900.0);
    assert_eq!(number(&wb, "=DAY(TRUE)"), 1.0);
}

// ---- cells, input and display ------------------------------------------------

/// Excel reads typed TRUE or FALSE, in any case, as a logical value;
/// anything else stays as it was read before.
#[test]
fn typed_true_and_false_are_booleans() {
    let library = UnitLibrary::new();
    for (typed, expected) in [
        ("TRUE", true),
        ("true", true),
        ("True", true),
        ("  FALSE ", false),
        ("false", false),
    ] {
        assert_eq!(
            parse_cell_entry(typed, &library),
            CellEntry::Boolean(expected),
            "{typed:?}"
        );
    }
    for typed in ["'TRUE", "TRUE story", "TRUEISH", "yes", "1"] {
        assert!(
            !matches!(parse_cell_entry(typed, &library), CellEntry::Boolean(_)),
            "{typed:?}"
        );
    }
    assert_eq!(
        parse_cell_entry("'TRUE", &library),
        CellEntry::Text("'TRUE".to_string())
    );
    assert_eq!(
        parse_cell_entry("=TRUE", &library),
        CellEntry::Formula("=TRUE".to_string())
    );
}

/// A formula whose result is a boolean stores a boolean, with no unit.
#[test]
fn a_formula_cell_stores_its_boolean() {
    let wb = book(&[("A1", "5"), ("A2", "=A1>3"), ("A3", "=AND(A2, A1<10)")]);
    let sheet = wb.get_sheet(0).unwrap();
    for a1 in ["A2", "A3"] {
        let cell = sheet.get(&addr(a1)).unwrap();
        assert_eq!(cell.value(), &CellValue::Boolean(true), "{a1}");
        assert!(cell.storage_unit().is_dimensionless(), "{a1}");
    }
}

/// The grid shows TRUE or FALSE; the editor starts with the same text,
/// which reads back as the same boolean, or with the formula.
#[test]
fn display_and_edit_text() {
    let library = UnitLibrary::new();
    assert_eq!(
        display_text(
            &CellValue::Boolean(true),
            "",
            NumberFormat::General,
            &library,
            None
        ),
        "TRUE"
    );
    assert_eq!(
        display_text(
            &CellValue::Boolean(false),
            "",
            NumberFormat::General,
            &library,
            None
        ),
        "FALSE"
    );
    let typed = Cell::with_boolean(false);
    assert_eq!(edit_text(&typed), "FALSE");
    assert_eq!(
        parse_cell_entry(&edit_text(&typed), &library).into_cell(),
        typed
    );
    let wb = book(&[("A1", "=1<2")]);
    let cell = wb.get_sheet(0).unwrap().get(&addr("A1")).unwrap();
    assert_eq!(edit_text(cell), "=1<2");

    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    let data = set_cell_impl(&state, None, "B2".into(), "true".into()).unwrap();
    assert!(matches!(data.value, CellValueData::Boolean { value: true }));
    assert_eq!(data.display_text, "TRUE");
    assert_eq!(data.edit_text, "TRUE");
    let data = set_cell_impl(&state, None, "B3".into(), "=NOT(B2)".into()).unwrap();
    assert!(matches!(
        data.value,
        CellValueData::Boolean { value: false }
    ));
    assert_eq!(data.display_text, "FALSE");
    assert_eq!(data.edit_text, "=NOT(B2)");
    let shown: HashMap<String, String> = get_sheet_cells_impl(&state, None)
        .unwrap()
        .into_iter()
        .map(|(a, d)| (a, d.display_text))
        .collect();
    assert_eq!(shown["B2"], "TRUE");
    assert_eq!(shown["B3"], "FALSE");
}

/// A boolean typed over a number with a unit replaces it; a number typed
/// over a boolean is a number.
#[test]
fn typing_over_a_cell() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "10 m".into()).unwrap();
    let data = set_cell_impl(&state, None, "A1".into(), "FALSE".into()).unwrap();
    assert!(matches!(
        data.value,
        CellValueData::Boolean { value: false }
    ));
    assert_eq!(data.storage_unit, "");
    let data = set_cell_impl(&state, None, "A1".into(), "4".into()).unwrap();
    assert!(matches!(data.value, CellValueData::Number { value } if value == 4.0));
}

// ---- file, history, sheets, MCP --------------------------------------------

/// Booleans, typed and computed, survive a save and a load; the file holds
/// them as `{"type": "Boolean", "value": ...}`.
#[test]
fn booleans_round_trip_through_the_file() {
    let wb = book(&[
        ("A1", "TRUE"),
        ("A2", "false"),
        ("A3", "=A1<>A2"),
        ("A4", "=A2"),
    ]);
    let json = WorkbookFile::from_workbook(&wb).to_json().unwrap();
    let raw: serde_json::Value = serde_json::from_str(&json).unwrap();
    let cells = &raw["workbook"]["sheets"][0]["cells"];
    assert_eq!(
        cells["A1"]["value"],
        json!({"type": "Boolean", "value": true})
    );
    assert_eq!(
        cells["A2"]["value"],
        json!({"type": "Boolean", "value": false})
    );

    let loaded = WorkbookFile::from_json(&json)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert!(loaded.1.is_empty(), "{:?}", loaded.1);
    let sheet = loaded.0.get_sheet(0).unwrap();
    let value = |a1: &str| sheet.get(&addr(a1)).unwrap().value().clone();
    assert_eq!(value("A1"), CellValue::Boolean(true));
    assert_eq!(value("A2"), CellValue::Boolean(false));
    assert_eq!(value("A3"), CellValue::Boolean(true));
    assert_eq!(value("A4"), CellValue::Boolean(false));
}

/// A boolean edit is one undo step, undone and redone exactly, and the
/// formulas that read it follow.
#[test]
fn undo_and_redo_a_boolean_edit() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "TRUE".into()).unwrap();
    set_cell_impl(&state, None, "A2".into(), "=IF(A1, 10, 20)".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "FALSE".into()).unwrap();
    let cells = || -> HashMap<String, CellValueData> {
        get_sheet_cells_impl(&state, None)
            .unwrap()
            .into_iter()
            .map(|(a, d)| (a, d.value))
            .collect()
    };
    let is = |v: &CellValueData, expected: bool| matches!(v, CellValueData::Boolean { value } if *value == expected);
    let num = |v: &CellValueData| match v {
        CellValueData::Number { value } => *value,
        other => panic!("{other:?}"),
    };
    assert!(is(&cells()["A1"], false));
    assert_eq!(num(&cells()["A2"]), 20.0);

    assert_eq!(undo_impl(&state).unwrap(), "Edit A1");
    assert!(is(&cells()["A1"], true));
    assert_eq!(num(&cells()["A2"]), 10.0);

    assert_eq!(redo_impl(&state).unwrap(), "Edit A1");
    assert!(is(&cells()["A1"], false));
    assert_eq!(num(&cells()["A2"]), 20.0);
}

/// Another sheet's boolean reads as on its own sheet.
#[test]
fn a_boolean_on_another_sheet() {
    let library = UnitLibrary::new();
    let mut wb = Workbook::new("t");
    let data = wb.add_sheet_with_name("Flags").unwrap();
    for (a1, text) in [("A1", "TRUE"), ("A2", "FALSE"), ("A3", "4")] {
        wb.set_cell(data, addr(a1), parse_cell_entry(text, &library).into_cell())
            .unwrap();
    }
    let put = |wb: &mut Workbook, a1: &str, formula: &str| {
        wb.set_cell(0, addr(a1), Cell::with_formula(formula))
            .unwrap();
    };
    put(&mut wb, "A1", "=Flags!A1");
    put(&mut wb, "A2", "=NOT(Flags!A2)");
    put(&mut wb, "A3", "=SUM(Flags!A1:A3)");
    put(&mut wb, "A4", "=COUNTIF(Flags!A1:A3, TRUE)");
    put(&mut wb, "A5", "=Flags!A1 + 1");
    let sheet = wb.get_sheet(0).unwrap();
    let value = |a1: &str| sheet.get(&addr(a1)).unwrap().value().clone();
    assert_eq!(value("A1"), CellValue::Boolean(true));
    assert_eq!(value("A2"), CellValue::Boolean(true));
    assert_eq!(value("A3"), CellValue::Number(4.0));
    assert_eq!(value("A4"), CellValue::Number(1.0));
    assert_eq!(value("A5"), CellValue::Number(2.0));
}

/// MCP: `write_cell` takes JSON true and false (and typed text "TRUE");
/// `read_cell` and `read_range` give the boolean back as JSON.
#[test]
fn mcp_reads_and_writes_booleans() {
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
    call("write_cell", json!({"cell_ref": "A1", "value": true}));
    call("write_cell", json!({"cell_ref": "A2", "value": "false"}));
    call(
        "write_cell",
        json!({"cell_ref": "A3", "value": "=AND(A1, NOT(A2))"}),
    );

    let a1 = call("read_cell", json!({"cell_ref": "A1"}));
    assert_eq!(a1["value"], json!(true));
    assert_eq!(a1["is_boolean"], json!(true));
    assert_eq!(a1["is_number"], json!(false));
    let a3 = call("read_cell", json!({"cell_ref": "A3"}));
    assert_eq!(a3["value"], json!(true));
    let range = call("read_range", json!({"range": "A1:A3"}));
    assert!(
        range.to_string().contains("false"),
        "read_range shows the boolean: {range}"
    );

    // A boolean has no unit.
    let args: HashMap<String, serde_json::Value> =
        serde_json::from_value(json!({"cell_ref": "B1", "value": true, "unit": "m"})).unwrap();
    assert_eq!(
        handler.handle_tool_call("write_cell", Some(args)).is_error,
        Some(true)
    );
    let wb = workbook.lock().unwrap();
    assert_eq!(
        wb.active_sheet().get(&addr("A2")).unwrap().value(),
        &CellValue::Boolean(false)
    );
}

/// A file saved by the app holds booleans, and loading it through the
/// commands shows them.
#[test]
fn save_and_load_through_the_commands() {
    let dir = std::env::temp_dir().join(format!("unicel_booleans_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("flags.usheet");
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "TRUE".into()).unwrap();
    set_cell_impl(&state, None, "A2".into(), "=A1=FALSE".into()).unwrap();
    save_workbook_impl(&state, path.to_string_lossy().into_owned()).unwrap();

    let other = AppState::default();
    load_workbook_impl(&other, path.to_string_lossy().into_owned()).unwrap();
    let cells: HashMap<String, String> = get_sheet_cells_impl(&other, None)
        .unwrap()
        .into_iter()
        .map(|(a, d)| (a, d.display_text))
        .collect();
    assert_eq!(cells["A1"], "TRUE");
    assert_eq!(cells["A2"], "FALSE");
    let _ = std::fs::remove_dir_all(dir);
}

/// Found by opening an export in Microsoft Excel: the functions that came
/// from Excel's Analysis ToolPak refuse a logical value (`#VALUE!`), typed
/// or read from a cell, where the built-in ones read it as 1 or 0.
#[test]
fn analysis_toolpak_functions_refuse_a_boolean() {
    let wb = book(&[("A1", "TRUE"), ("A2", "3"), ("A3", "45000")]);
    for formula in [
        "=MROUND(TRUE, 3)",
        "=MROUND(A1, 3)",
        "=MROUND(A2>0, 3)",
        "=MROUND(7, TRUE)",
        "=QUOTIENT(TRUE, 3)",
        "=QUOTIENT(A1, 3)",
        "=QUOTIENT(7, A2>0)",
        "=GCD(TRUE, 4)",
        "=LCM(4, A1)",
        "=RANDBETWEEN(FALSE, 3)",
        "=EDATE(A3, TRUE)",
        "=EOMONTH(TRUE, 1)",
        "=ISEVEN(TRUE)",
        "=ISODD(A1)",
    ] {
        let result = eval(&wb, formula);
        assert!(
            matches!(result, Err(EvalError::InvalidOperation(_))),
            "{formula}: {result:?}"
        );
    }
    // The built-in neighbours still read TRUE as 1.
    assert_eq!(number(&wb, "=ROUND(TRUE, 0)"), 1.0);
    assert_eq!(number(&wb, "=MOD(TRUE, 3)"), 1.0);
    assert_eq!(number(&wb, "=INT(A1)"), 1.0);
    // And the family is unchanged for numbers.
    assert_eq!(number(&wb, "=MROUND(7, 3)"), 6.0);
    assert_eq!(number(&wb, "=QUOTIENT(7, 3)"), 2.0);
}
