//! References to other sheets (`Sheet2!A1`, `'My Sheet'!A1:B3`): syntax,
//! evaluation with units, warnings and errors, ranges and every family of
//! range function, recalculation across sheets, cycles, row and column
//! edits, renaming and deleting sheets, undo and redo, and save and load.

use unicel_lib::commands::workbook::{
    create_workbook_impl, delete_row_impl, delete_sheet_impl, redo_impl, rename_sheet_impl,
    set_cell_impl, undo_impl, AppState,
};
use unicel_lib::core::cell::{Cell, CellValue};
use unicel_lib::core::cell_input::parse_cell_entry;
use unicel_lib::core::formula::{parse_formula, Expr};
use unicel_lib::core::table::{CellAddr, SheetError};
use unicel_lib::core::units::UnitLibrary;
use unicel_lib::core::workbook::{Workbook, WorkbookError};
use unicel_lib::formats::json::WorkbookFile;

fn addr(a1: &str) -> CellAddr {
    CellAddr::parse(a1).unwrap()
}

/// Type `text` into a cell, as the app does (`=...` is a formula, `5 m` a
/// number with a unit, anything else text).
fn put(wb: &mut Workbook, sheet: usize, a1: &str, text: &str) {
    try_put(wb, sheet, a1, text).unwrap_or_else(|e| panic!("{a1} = {text}: {e}"));
}

fn try_put(wb: &mut Workbook, sheet: usize, a1: &str, text: &str) -> Result<(), WorkbookError> {
    let library = UnitLibrary::new();
    let cell = parse_cell_entry(text, &library).into_cell();
    wb.set_cell(sheet, addr(a1), cell)
}

fn cell<'w>(wb: &'w Workbook, sheet: usize, a1: &str) -> &'w Cell {
    wb.get_sheet(sheet)
        .unwrap()
        .get(&addr(a1))
        .unwrap_or_else(|| panic!("no cell {a1} on sheet {sheet}"))
}

fn number(wb: &Workbook, sheet: usize, a1: &str) -> f64 {
    let c = cell(wb, sheet, a1);
    c.as_number()
        .unwrap_or_else(|| panic!("{a1} on sheet {sheet} is {:?}", c.value()))
}

fn unit(wb: &Workbook, sheet: usize, a1: &str) -> String {
    cell(wb, sheet, a1).storage_unit().canonical().to_string()
}

fn error_code(wb: &Workbook, sheet: usize, a1: &str) -> Option<String> {
    cell(wb, sheet, a1).error_code().map(str::to_string)
}

fn formula(wb: &Workbook, sheet: usize, a1: &str) -> String {
    cell(wb, sheet, a1).formula().unwrap().to_string()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn is_circular(result: Result<(), WorkbookError>) -> bool {
    matches!(
        result,
        Err(WorkbookError::Sheet(SheetError::CircularReference(_)))
    )
}

/// `Main` (0), `Data` (1), `My Sheet` (2).
fn three_sheets() -> Workbook {
    let mut wb = Workbook::new("t");
    wb.rename_sheet(0, "Main").unwrap();
    wb.add_sheet_with_name("Data").unwrap();
    wb.add_sheet_with_name("My Sheet").unwrap();
    wb
}

// ---------------------------------------------------------------------------
// 1. Syntax
// ---------------------------------------------------------------------------

#[test]
fn sheet_references_parse_and_print_as_excel_writes_them() {
    for (typed, printed) in [
        ("=Data!A1", "Data!A1"),
        ("='Data'!A1", "Data!A1"),
        ("='My Sheet'!B2 * 2", "'My Sheet'!B2 * 2"),
        ("='Bob''s'!A1", "'Bob''s'!A1"),
        ("=SUM(Data!A1:B3)", "SUM(Data!A1:B3)"),
        ("=SUM('2024 Q1'!A1:A9, A1)", "SUM('2024 Q1'!A1:A9, A1)"),
        ("='Q1'!A1 + 'R1C1'!A1", "'Q1'!A1 + 'R1C1'!A1"),
        ("=Sheet10!A1 & \"!\"", "Sheet10!A1 & \"!\""),
    ] {
        let expr = parse_formula(typed).unwrap();
        assert_eq!(expr.to_string(), printed, "{typed}");
        assert_eq!(parse_formula(printed).unwrap(), expr, "{printed}");
    }
    // A range of another sheet keeps the sheet on its first corner only.
    let expr = parse_formula("=SUM(Data!A1:B3)").unwrap();
    let Expr::Function { args, .. } = expr else {
        panic!()
    };
    assert!(matches!(&args[0], Expr::SheetRef { sheet, reference }
        if sheet == "Data" && matches!(reference.as_ref(), Expr::Range { .. })));
}

#[test]
fn the_rest_of_the_language_is_unchanged() {
    for formula in [
        "=5m + 2ft",
        "=100m/A1",
        "=rate * 2",
        "=#REF! + 1",
        "=TRUE",
        "=\"a!b\" & \"c\"",
        "=$15 * 2",
        "=SUM(A1:A3)",
    ] {
        let expr = parse_formula(formula).unwrap();
        let mut qualified = false;
        expr.walk(&mut |node| qualified |= matches!(node, Expr::SheetRef { .. }));
        assert!(!qualified, "{formula}");
    }
}

// ---------------------------------------------------------------------------
// 2. Evaluation
// ---------------------------------------------------------------------------

#[test]
fn values_units_and_conversions_come_from_the_other_sheet() {
    let mut wb = three_sheets();
    put(&mut wb, 1, "A1", "1 m");
    put(&mut wb, 1, "A2", "Widget");
    put(&mut wb, 2, "B2", "30 cm");
    put(&mut wb, 0, "A1", "50 cm");

    put(&mut wb, 0, "B1", "=Data!A1");
    assert_eq!(number(&wb, 0, "B1"), 1.0);
    assert_eq!(unit(&wb, 0, "B1"), "m");

    // The left operand's unit wins, across sheets as on one.
    put(&mut wb, 0, "B2", "=Data!A1 + A1");
    assert!(close(number(&wb, 0, "B2"), 1.5));
    assert_eq!(unit(&wb, 0, "B2"), "m");
    put(&mut wb, 0, "B3", "=A1 + Data!A1 + 'My Sheet'!B2");
    assert!(close(number(&wb, 0, "B3"), 180.0));
    assert_eq!(unit(&wb, 0, "B3"), "cm");

    // Products combine units; text comes through as text.
    put(&mut wb, 0, "B4", "=Data!A1 * 'my sheet'!B2");
    assert_eq!(number(&wb, 0, "B4"), 30.0);
    assert_eq!(unit(&wb, 0, "B4"), "cm*m");
    put(&mut wb, 0, "B5", "=Data!A2 & \"s\"");
    assert_eq!(cell(&wb, 0, "B5").as_text(), Some("Widgets"));
    put(&mut wb, 0, "B6", "=CONVERT(Data!A1, 1ft)");
    assert!(close(number(&wb, 0, "B6"), 1.0 / 0.3048));
    assert_eq!(unit(&wb, 0, "B6"), "ft");
}

#[test]
fn sheet_names_match_ignoring_case() {
    let mut wb = three_sheets();
    put(&mut wb, 2, "A1", "7");
    put(&mut wb, 0, "A1", "='MY SHEET'!A1 + 'my sheet'!A1 + DATA!B1");
    // DATA!B1 is blank: a blank cell is a reference error, as on one sheet.
    assert_eq!(error_code(&wb, 0, "A1").as_deref(), Some("#REF!"));
    put(&mut wb, 1, "B1", "1");
    assert_eq!(number(&wb, 0, "A1"), 15.0);
    // The formula keeps the spelling it was typed with.
    assert_eq!(
        formula(&wb, 0, "A1"),
        "='MY SHEET'!A1 + 'my sheet'!A1 + DATA!B1"
    );
    // A sheet may refer to itself by name.
    put(&mut wb, 0, "B1", "=main!A1 * 2");
    assert_eq!(number(&wb, 0, "B1"), 30.0);
}

#[test]
fn warnings_travel_like_values() {
    let mut wb = three_sheets();
    put(&mut wb, 1, "A1", "=5 m + 10 s");
    assert!(cell(&wb, 1, "A1").warning().is_some());
    put(&mut wb, 0, "A1", "=Data!A1 + 1 s");
    // A fresh fail-soft operation on this sheet warns here too.
    assert!(cell(&wb, 0, "A1").warning().is_some());
    put(&mut wb, 0, "A2", "=Data!A1 * 2");
    assert_eq!(number(&wb, 0, "A2"), 30.0);
    // The same formula on the data sheet gives the same result.
    put(&mut wb, 1, "A2", "=A1 * 2");
    assert_eq!(cell(&wb, 0, "A2").warning(), cell(&wb, 1, "A2").warning());
}

#[test]
fn each_error_kind_is_carried_across_sheets() {
    let mut wb = three_sheets();
    for (a1, failing, code) in [
        ("A1", "=1/0", "#DIV/0!"),
        ("A2", "=NA()", "#N/A"),
        ("A3", "=#REF!", "#REF!"),
        ("A4", "=no_such_name", "#NAME?"),
        ("A5", "=\"x\" * 2", "#VALUE!"),
    ] {
        put(&mut wb, 1, a1, failing);
        assert_eq!(error_code(&wb, 1, a1).as_deref(), Some(code), "{failing}");
        put(&mut wb, 0, a1, &format!("=Data!{a1} + 1"));
        assert_eq!(error_code(&wb, 0, a1).as_deref(), Some(code), "{failing}");
        // And through a range function that propagates errors.
        put(
            &mut wb,
            0,
            &format!("B{}", &a1[1..]),
            &format!("=INDEX(Data!{a1}:{a1}, 1)"),
        );
        put(
            &mut wb,
            1,
            &format!("B{}", &a1[1..]),
            &format!("=INDEX({a1}:{a1}, 1)"),
        );
        assert_eq!(
            error_code(&wb, 0, &format!("B{}", &a1[1..])),
            error_code(&wb, 1, &format!("B{}", &a1[1..])),
            "{failing}"
        );
    }
    // IFERROR / ISNA see the kind as on one sheet.
    put(&mut wb, 0, "C1", "=IFNA(Data!A2, 5)");
    assert_eq!(number(&wb, 0, "C1"), 5.0);
    put(&mut wb, 0, "C2", "=ISNA(Data!A1)");
    assert_eq!(cell(&wb, 0, "C2").value(), &CellValue::Boolean(false));
    put(&mut wb, 0, "C3", "=ISERROR(Data!A1)");
    assert_eq!(cell(&wb, 0, "C3").value(), &CellValue::Boolean(true));
}

#[test]
fn a_missing_sheet_is_a_reference_error_until_it_exists() {
    let mut wb = three_sheets();
    put(&mut wb, 0, "A1", "=Later!A1 * 2");
    put(&mut wb, 0, "A2", "=SUM('Not Yet'!A1:A3)");
    put(&mut wb, 0, "A3", "=COUNTA('Not Yet'!A1:A3)");
    assert_eq!(error_code(&wb, 0, "A1").as_deref(), Some("#REF!"));
    assert_eq!(error_code(&wb, 0, "A2").as_deref(), Some("#REF!"));
    assert!(cell(&wb, 0, "A1")
        .value()
        .as_error()
        .unwrap()
        .contains("Later"));
    // The formulas are stored as typed.
    assert_eq!(formula(&wb, 0, "A1"), "=Later!A1 * 2");

    // The sheet appears: the range reads it (empty, so 0), and edits there
    // reach the formulas.
    let later = wb.add_sheet_with_name("not yet").unwrap();
    assert_eq!(number(&wb, 0, "A2"), 0.0);
    assert_eq!(number(&wb, 0, "A3"), 0.0);
    put(&mut wb, later, "A2", "4");
    assert_eq!(number(&wb, 0, "A2"), 4.0);
    assert_eq!(number(&wb, 0, "A3"), 1.0);

    // A sheet renamed to the missing name connects too.
    put(&mut wb, 2, "A1", "21");
    wb.rename_sheet(2, "Later").unwrap();
    assert_eq!(number(&wb, 0, "A1"), 42.0);
    put(&mut wb, 2, "A1", "5");
    assert_eq!(number(&wb, 0, "A1"), 10.0);
}

/// Every family of range function gives the same answer over a range of
/// another sheet as over the same range on its own sheet: values, units,
/// warnings and error codes.
#[test]
fn every_range_function_reads_another_sheet_like_its_own() {
    let mut wb = three_sheets();
    let data = [
        ("A1", "1 m"),
        ("A2", "250 cm"),
        ("A3", "3 m"),
        ("A4", "apple"),
        ("A6", "4 m"),
        ("B1", "10"),
        ("B2", "20"),
        ("B3", "30"),
        ("B4", "40"),
        ("B5", "50"),
        ("B6", "60"),
        ("C1", "x"),
        ("C2", "y"),
        ("C3", "x"),
        ("C4", "z"),
        ("C5", "x"),
        ("C6", "y"),
        ("D1", "=1/0"),
        ("D2", "5 s"),
    ];
    for (a1, text) in data {
        put(&mut wb, 1, a1, text);
    }
    let formulas = [
        // aggregate
        "SUM({}A1:A6)",
        "AVERAGE({}A1:A6)",
        "MIN({}A1:A6)",
        "MAX({}B1:B6)",
        "COUNT({}A1:C6)",
        "COUNTA({}A1:C6)",
        "COUNTBLANK({}A1:D6)",
        "SUM({}A1:A6) + SUM({}D2:D2)",
        // conditional
        "SUMIF({}C1:C6, \"x\", {}B1:B6)",
        "COUNTIF({}C1:C6, \"y\")",
        "AVERAGEIFS({}B1:B6, {}C1:C6, \"x\", {}B1:B6, \">10\")",
        "MAXIFS({}A1:A6, {}C1:C6, \"x\")",
        // statistical
        "MEDIAN({}B1:B6)",
        "STDEV({}B1:B6)",
        "LARGE({}A1:A6, 2)",
        "PERCENTILE({}B1:B6, 0.3)",
        "CORREL({}B1:B6, {}B1:B6)",
        "SLOPE({}B1:B3, {}A1:A3)",
        // lookup
        "VLOOKUP(\"z\", {}C1:C6, 1, FALSE)",
        "INDEX({}A1:B6, 2, 1)",
        "MATCH(30, {}B1:B6, 0)",
        "XLOOKUP(\"y\", {}C1:C6, {}B1:B6)",
        "HLOOKUP(10, {}B1:B6, 3, FALSE)",
        // math
        "SUMPRODUCT({}B1:B3, {}B4:B6)",
        "PRODUCT({}B1:B3)",
        // logical (ranges are read as Excel reads them, here as on one sheet)
        "XOR({}B1:B6)",
        "AND({}B1:B6)",
        "OR({}A1:A6)",
        // text
        "TEXTJOIN(\"-\", TRUE, {}C1:C6)",
        "CONCAT({}C1:C3)",
        // errors inside a range
        "SUM({}D1:D2)",
        "IFERROR(INDEX({}D1:D2, 1), 0)",
        // single cells read through functions
        "ISBLANK({}A5)",
        "ISTEXT({}A4)",
        "N({}A1)",
    ];
    let mut errors = Vec::new();
    for (row, template) in (1..).zip(formulas) {
        let local = format!("={}", template.replace("{}", ""));
        let remote = format!("={}", template.replace("{}", "Data!"));
        let here = format!("H{row}");
        put(&mut wb, 1, &here, &local);
        put(&mut wb, 0, &here, &remote);
        let (a, b) = (cell(&wb, 1, &here), cell(&wb, 0, &here));
        if b.is_error() {
            errors.push(template);
        }
        assert_eq!(a.error_code(), b.error_code(), "{template}: {a:?} / {b:?}");
        assert_eq!(a.warning(), b.warning(), "{template}");
        match (a.value(), b.value()) {
            (CellValue::Number(x), CellValue::Number(y)) => {
                assert!(close(*x, *y), "{template}: {x} vs {y}");
                assert_eq!(
                    a.storage_unit().canonical(),
                    b.storage_unit().canonical(),
                    "{template}"
                );
            }
            (CellValue::Error(_), CellValue::Error(_)) => {}
            (x, y) => assert_eq!(x, y, "{template}"),
        }
    }
    // Only the deliberate failures fail (none, since AND reads a range).
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(cell(&wb, 0, "H27").value(), &CellValue::Boolean(true)); // AND
                                                                        // The ones that matter compute what they should.
    assert!(close(number(&wb, 0, "H1"), 10.5)); // 1 + 2.5 + 3 + 4 metres
    assert_eq!(unit(&wb, 0, "H1"), "m");
    assert_eq!(number(&wb, 0, "H9"), 90.0); // SUMIF
    assert_eq!(cell(&wb, 0, "H19").as_text(), Some("z")); // VLOOKUP
}

#[test]
fn a_huge_range_on_another_sheet_costs_its_cells_not_its_area() {
    let mut wb = three_sheets();
    put(&mut wb, 1, "B7", "2");
    put(&mut wb, 1, "ZZZ9000", "3");
    let start = std::time::Instant::now();
    put(&mut wb, 0, "A1", "=SUM(Data!A1:ZZZ9999)");
    put(&mut wb, 0, "A2", "=COUNTBLANK(Data!A1:ZZZ9999)");
    assert_eq!(number(&wb, 0, "A1"), 5.0);
    assert_eq!(number(&wb, 0, "A2"), (18_278.0 * 9_999.0) - 2.0);
    put(&mut wb, 1, "ZZ5000", "10");
    assert_eq!(number(&wb, 0, "A1"), 15.0);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "took {:?}",
        start.elapsed()
    );
}

// ---------------------------------------------------------------------------
// 3. Dependencies and recalculation across sheets
// ---------------------------------------------------------------------------

#[test]
fn edits_reach_other_sheets_transitively_and_back() {
    let mut wb = three_sheets();
    put(&mut wb, 0, "A1", "2 m");
    put(&mut wb, 1, "A1", "=Main!A1 * 3"); // 6 m
    put(&mut wb, 2, "A1", "=SUM(Data!A1:A2) + 1 m"); // 7 m
    put(&mut wb, 0, "B1", "='My Sheet'!A1 * 2"); // 14 m, back on Main
    put(&mut wb, 1, "B1", "=Main!B1 + A1"); // 20 m
    assert_eq!(number(&wb, 0, "B1"), 14.0);
    assert_eq!(number(&wb, 1, "B1"), 20.0);

    put(&mut wb, 0, "A1", "10 m");
    assert_eq!(number(&wb, 1, "A1"), 30.0);
    assert_eq!(number(&wb, 2, "A1"), 31.0);
    assert_eq!(number(&wb, 0, "B1"), 62.0);
    assert_eq!(number(&wb, 1, "B1"), 92.0);

    // A cell created later inside a range on another sheet is read.
    put(&mut wb, 1, "A2", "100 cm");
    assert_eq!(number(&wb, 2, "A1"), 32.0);
    assert_eq!(number(&wb, 0, "B1"), 64.0);
    assert_eq!(number(&wb, 1, "B1"), 94.0);

    // Through a name on another sheet, too.
    wb.create_named_range("base", 0, addr("A1")).unwrap();
    put(&mut wb, 2, "B1", "=base * 2");
    put(&mut wb, 0, "A1", "1 m");
    assert_eq!(number(&wb, 2, "B1"), 2.0);
    assert_eq!(number(&wb, 0, "B1"), 10.0); // (3 + 1 + 1) * 2
}

#[test]
fn cycles_across_sheets_are_refused_like_cycles_on_one() {
    let mut wb = three_sheets();
    put(&mut wb, 0, "A1", "=Data!A1 + 1");
    assert!(is_circular(try_put(&mut wb, 1, "A1", "=Main!A1")));
    assert!(wb.get_sheet(1).unwrap().get(&addr("A1")).is_none());
    // Through ranges and a third sheet.
    put(&mut wb, 1, "A1", "=SUM('My Sheet'!A1:B5)");
    assert!(is_circular(try_put(&mut wb, 2, "B3", "=MAX(Main!A1:A2)")));
    // Through a range on its own sheet named by a qualifier.
    assert!(is_circular(try_put(&mut wb, 0, "A2", "=SUM(MAIN!A1:A3)")));
    // The rejected formulas left the dependencies as they were.
    put(&mut wb, 2, "B3", "5");
    assert_eq!(number(&wb, 0, "A1"), 6.0);

    // Through names on different sheets: refused, never a stall.
    wb.create_named_range("left", 0, addr("C1")).unwrap();
    wb.create_named_range("right", 1, addr("C1")).unwrap();
    put(&mut wb, 0, "C1", "=right + 1");
    assert!(is_circular(try_put(&mut wb, 1, "C1", "=left + 1")));
    put(&mut wb, 1, "C1", "=2");
    assert_eq!(number(&wb, 0, "C1"), 3.0);
    // A name created over a cycle is refused too.
    put(&mut wb, 1, "D1", "=lefty * 2");
    put(&mut wb, 0, "D1", "=Data!D1 + 1");
    assert!(matches!(
        wb.create_named_range("lefty", 0, addr("D1")),
        Err(WorkbookError::CircularName { .. })
    ));
}

#[test]
fn a_cycle_through_sheets_in_a_file_is_kept_and_marked() {
    // Two sheets that point at each other, written straight into a file.
    let mut wb = three_sheets();
    put(&mut wb, 0, "A1", "=1");
    put(&mut wb, 1, "A1", "=Main!A1 + 1");
    let mut file = WorkbookFile::from_workbook(&wb);
    let json = serde_json::to_string(&file).unwrap();
    let json = json.replace("\"=1\"", "\"=Data!A1 + 1\"");
    assert_ne!(json, serde_json::to_string(&file).unwrap());
    file = serde_json::from_str(&json).unwrap();
    let (loaded, warnings) = file.to_workbook_with_warnings().unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let codes = [error_code(&loaded, 0, "A1"), error_code(&loaded, 1, "A1")];
    assert!(
        codes.iter().all(|c| c.as_deref() == Some("#REF!")),
        "{codes:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Structure changes
// ---------------------------------------------------------------------------

/// `Data` holds numbers in A1:A5; `Main` refers to them from several
/// formulas, and has its own A-column numbers that must not move.
fn structure_workbook() -> Workbook {
    let mut wb = three_sheets();
    for row in 1..=5 {
        put(&mut wb, 1, &format!("A{row}"), &format!("{row}"));
        put(&mut wb, 0, &format!("A{row}"), &format!("{}", row * 100));
    }
    put(&mut wb, 0, "C1", "=Data!A3 + A3");
    put(&mut wb, 0, "C2", "=SUM(Data!A2:A4)");
    put(&mut wb, 0, "C3", "=SUM(Data!A1:A5) + SUM(A1:A5)");
    put(&mut wb, 1, "C1", "=A3 + Data!A4");
    wb
}

#[test]
fn inserting_rows_on_a_sheet_moves_references_to_it_everywhere() {
    let mut wb = structure_workbook();
    wb.insert_row_before(1, 2).unwrap();
    assert_eq!(formula(&wb, 0, "C1"), "=Data!A4 + A3");
    assert_eq!(formula(&wb, 0, "C2"), "=SUM(Data!A3:A5)");
    assert_eq!(formula(&wb, 0, "C3"), "=SUM(Data!A1:A6) + SUM(A1:A5)");
    assert_eq!(formula(&wb, 1, "C1"), "=A4 + Data!A5");
    assert_eq!(number(&wb, 0, "C1"), 303.0);
    assert_eq!(number(&wb, 0, "C2"), 9.0);
    assert_eq!(number(&wb, 0, "C3"), 1515.0);
    assert_eq!(number(&wb, 1, "C1"), 7.0);

    // Inserting on Main moves Main's own references only.
    wb.insert_column_before(0, "A").unwrap();
    assert_eq!(formula(&wb, 0, "D1"), "=Data!A4 + B3");
    assert_eq!(formula(&wb, 1, "C1"), "=A4 + Data!A5");
}

#[test]
fn deleting_rows_and_columns_turns_lost_targets_into_reference_errors() {
    let mut wb = structure_workbook();
    wb.delete_row(1, 3).unwrap();
    assert_eq!(formula(&wb, 0, "C1"), "=#REF! + A3");
    assert_eq!(error_code(&wb, 0, "C1").as_deref(), Some("#REF!"));
    // Ranges shrink.
    assert_eq!(formula(&wb, 0, "C2"), "=SUM(Data!A2:A3)");
    assert_eq!(number(&wb, 0, "C2"), 6.0);
    assert_eq!(formula(&wb, 0, "C3"), "=SUM(Data!A1:A4) + SUM(A1:A5)");
    assert_eq!(number(&wb, 0, "C3"), 1512.0);
    // Data's own formula: its unqualified and self-qualified references.
    assert_eq!(formula(&wb, 1, "C1"), "=#REF! + Data!A3");

    wb.delete_column(1, "A").unwrap();
    assert_eq!(formula(&wb, 0, "C2"), "=SUM(#REF!)");
    assert_eq!(error_code(&wb, 0, "C2").as_deref(), Some("#REF!"));
    // Main's unqualified A column is untouched.
    assert_eq!(formula(&wb, 0, "C3"), "=SUM(#REF!) + SUM(A1:A5)");
}

#[test]
fn renaming_a_sheet_rewrites_references_to_it() {
    let mut wb = structure_workbook();
    put(&mut wb, 2, "A1", "=data!A1 * 2");
    wb.rename_sheet(1, "Raw Data").unwrap();
    assert_eq!(formula(&wb, 0, "C1"), "='Raw Data'!A3 + A3");
    assert_eq!(formula(&wb, 0, "C2"), "=SUM('Raw Data'!A2:A4)");
    assert_eq!(formula(&wb, 1, "C1"), "=A3 + 'Raw Data'!A4");
    assert_eq!(formula(&wb, 2, "A1"), "='Raw Data'!A1 * 2");
    // Formulas that do not refer to it keep their text.
    put(&mut wb, 2, "A2", "=1+1");
    wb.rename_sheet(1, "Bob's").unwrap();
    assert_eq!(formula(&wb, 2, "A2"), "=1+1");
    assert_eq!(formula(&wb, 2, "A1"), "='Bob''s'!A1 * 2");
    assert_eq!(number(&wb, 2, "A1"), 2.0);
    put(&mut wb, 1, "A1", "50");
    assert_eq!(number(&wb, 2, "A1"), 100.0);
    // A plain name stands bare again.
    wb.rename_sheet(1, "Plain").unwrap();
    assert_eq!(formula(&wb, 2, "A1"), "=Plain!A1 * 2");
}

#[test]
fn deleting_a_sheet_turns_references_to_it_into_reference_errors() {
    let mut wb = structure_workbook();
    put(&mut wb, 2, "A1", "=Main!A1 + 1");
    wb.remove_sheet(1).unwrap();
    assert_eq!(formula(&wb, 0, "C1"), "=#REF! + A3");
    assert_eq!(formula(&wb, 0, "C3"), "=SUM(#REF!) + SUM(A1:A5)");
    assert_eq!(error_code(&wb, 0, "C3").as_deref(), Some("#REF!"));
    // A sheet that moved down an index is still read by name.
    assert_eq!(number(&wb, 1, "A1"), 101.0);
    put(&mut wb, 0, "A1", "1");
    assert_eq!(number(&wb, 1, "A1"), 2.0);
    // A new sheet with the old name does not revive the references.
    let again = wb.add_sheet_with_name("Data").unwrap();
    put(&mut wb, again, "A3", "1");
    assert_eq!(error_code(&wb, 0, "C1").as_deref(), Some("#REF!"));
}

#[test]
fn undo_and_redo_restore_cross_sheet_edits_exactly() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    let set = |sheet: usize, a1: &str, text: &str| {
        set_cell_impl(&state, Some(sheet), a1.into(), text.into()).unwrap();
    };
    unicel_lib::commands::workbook::add_sheet_impl(&state).unwrap();
    for row in 1..=4 {
        set(1, &format!("A{row}"), &format!("{row} m"));
    }
    set(0, "A1", "=SUM(Sheet2!A1:A4)");
    set(0, "A2", "=Sheet2!A3 * 2");
    let picture = |state: &AppState| {
        state
            .with_workbook(|wb| {
                let mut cells = Vec::new();
                for sheet in 0..wb.sheet_count() {
                    let s = wb.get_sheet(sheet).unwrap();
                    let mut addresses = s.cell_addresses();
                    addresses.sort();
                    for a in addresses {
                        let c = s.get(&a).unwrap();
                        cells.push(format!(
                            "{}!{a} {:?} {:?} {}",
                            s.name(),
                            c.formula(),
                            c.value(),
                            c.storage_unit()
                        ));
                    }
                }
                Ok(cells)
            })
            .unwrap()
    };
    type Step = Box<dyn Fn(&AppState)>;
    let steps: Vec<Step> = vec![
        Box::new(|s| delete_row_impl(s, Some(1), 3).unwrap()),
        Box::new(|s| rename_sheet_impl(s, 1, "Two Words".into()).unwrap()),
        Box::new(|s| {
            set_cell_impl(s, Some(1), "A1".into(), "10 m".into()).unwrap();
        }),
        Box::new(|s| delete_sheet_impl(s, 1).unwrap()),
    ];
    for step in &steps {
        let before = picture(&state);
        step(&state);
        let after = picture(&state);
        assert_ne!(before, after);
        undo_impl(&state).unwrap();
        assert_eq!(picture(&state), before);
        redo_impl(&state).unwrap();
        assert_eq!(picture(&state), after);
    }
    let last = picture(&state);
    assert!(last.iter().any(|c| c.contains("SUM(#REF!)")), "{last:?}");
}

// ---------------------------------------------------------------------------
// 5. File format
// ---------------------------------------------------------------------------

#[test]
fn cross_sheet_formulas_survive_save_and_load_whatever_the_sheet_order() {
    let mut wb = three_sheets();
    // Main reads sheets that come after it; My Sheet reads Main.
    put(&mut wb, 1, "A1", "2 ft");
    put(&mut wb, 1, "A2", "30 cm");
    put(&mut wb, 0, "A1", "=SUM(Data!A1:A2)");
    put(&mut wb, 0, "A2", "='My Sheet'!A1 * 2");
    put(&mut wb, 2, "A1", "=Main!A1 + 1 m");
    wb.create_named_range("total", 2, addr("A1")).unwrap();
    put(&mut wb, 1, "B1", "=total * 3");

    let file = WorkbookFile::from_workbook(&wb);
    let dir = std::env::temp_dir().join(format!("unicel_cross_sheet_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cross.usheet");
    file.save_to_file(&path).unwrap();
    let (loaded, warnings) = WorkbookFile::load_from_file(&path)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(warnings.is_empty(), "{warnings:?}");
    for (sheet, a1) in [(0, "A1"), (0, "A2"), (2, "A1"), (1, "B1")] {
        assert_eq!(formula(&loaded, sheet, a1), formula(&wb, sheet, a1));
        assert!(close(number(&loaded, sheet, a1), number(&wb, sheet, a1)));
        assert_eq!(unit(&loaded, sheet, a1), unit(&wb, sheet, a1));
    }
    // And the loaded workbook keeps recalculating across sheets.
    let mut loaded = loaded;
    put(&mut loaded, 1, "A1", "1 m");
    assert!(close(number(&loaded, 0, "A1"), 1.3));
    assert!(close(number(&loaded, 0, "A2"), 4.6));
    assert!(close(number(&loaded, 1, "B1"), 6.9));
}

// ---------------------------------------------------------------------------
// 7. The MCP server
// ---------------------------------------------------------------------------

#[test]
fn mcp_writes_recalculate_other_sheets_and_refuse_cycles_through_them() {
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use unicel_lib::mcp::ToolHandler;

    let workbook = Arc::new(Mutex::new(three_sheets()));
    let handler = ToolHandler::new(workbook.clone(), Arc::new(UnitLibrary::new()));
    let write = |sheet: &str, a1: &str, value: serde_json::Value| {
        let args = HashMap::from([
            ("sheet_name".to_string(), json!(sheet)),
            ("cell_ref".to_string(), json!(a1)),
            ("value".to_string(), value),
        ]);
        handler.handle_tool_call("write_cell", Some(args)).is_error == Some(false)
    };
    assert!(write("Data", "A1", json!("2 m")));
    assert!(write("Main", "A1", json!("=Data!A1 * 3")));
    assert!(write("My Sheet", "A1", json!("=Main!A1 + 1 m")));
    assert!(write("Data", "A1", json!("4 m")));
    {
        let wb = workbook.lock().unwrap();
        assert_eq!(number(&wb, 0, "A1"), 12.0);
        assert_eq!(number(&wb, 2, "A1"), 13.0);
    }
    // A cycle through two other sheets is refused and nothing changes.
    assert!(!write("Data", "A1", json!("='My Sheet'!A1")));
    let wb = workbook.lock().unwrap();
    assert_eq!(cell(&wb, 1, "A1").formula(), None);
    assert_eq!(number(&wb, 1, "A1"), 4.0);
    assert_eq!(number(&wb, 2, "A1"), 13.0);
}

/// Functions that read a reference's shape or lend a cell's unit work on a
/// qualified reference as on a local one.
#[test]
fn shape_functions_and_convert_take_qualified_references() {
    let mut wb = Workbook::new("shapes");
    wb.add_sheet_with_name("Data").unwrap();
    put(&mut wb, 1, "B2", "3 ft");
    put(&mut wb, 1, "C4", "km");
    put(&mut wb, 0, "A1", "=ROWS(Data!B2:D5)");
    put(&mut wb, 0, "A2", "=COLUMNS(Data!B2:D5)");
    put(&mut wb, 0, "A3", "=ROW(Data!B2)");
    put(&mut wb, 0, "A4", "=COLUMN(Data!C4)");
    put(&mut wb, 0, "A5", "=CONVERT(1 m, Data!B2)");
    put(&mut wb, 0, "A6", "=CONVERT(1500 m, Data!C4)");
    assert_eq!(number(&wb, 0, "A1"), 4.0);
    assert_eq!(number(&wb, 0, "A2"), 3.0);
    assert_eq!(number(&wb, 0, "A3"), 2.0);
    assert_eq!(number(&wb, 0, "A4"), 3.0);
    assert!(close(number(&wb, 0, "A5"), 1.0 / 0.3048));
    assert_eq!(unit(&wb, 0, "A5"), "ft");
    assert!(close(number(&wb, 0, "A6"), 1.5));
    assert_eq!(unit(&wb, 0, "A6"), "km");
}
