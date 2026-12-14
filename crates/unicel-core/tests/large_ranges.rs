//! Large ranges cost what they hold, not their area.
//!
//! A range is read from the cells that exist (decision O9): `SUM(A1:ZZZ9999)`
//! over a sheet of a few dozen cells must not visit the rectangle's 182
//! million addresses, and the dependency graph records it as one rectangle
//! rather than one edge per cell. These tests check that every function
//! family that reads ranges gives the same answer over a huge sparse
//! rectangle as over the tight rectangle around the data, that blanks are
//! still counted where they matter, and that entering, evaluating and
//! recalculating stay fast.
//!
//! Measured in a debug build on the development machine (before the change
//! -> after):
//! - `SUM(A1:ZZ9999)` (7 million addresses) over 30 cells: entering 48 s,
//!   evaluating 14 s, recalculating after an edit 14 s -> about 0.1 ms each.
//!   `A1:ZZZ9999` is 26 times larger and was not measurable (the graph alone
//!   would hold 182 million edges); after, about 0.1 ms each.
//! - 2,000 formulas `=SUM(A1:A1000)` over 1,000 numbers: entering 11.2 s ->
//!   0.08 s, recalculating them all 5.3 s -> 2.7 s, recalculating after one
//!   edit 5.5 s -> 2.7 s (nearly all of it evaluating 2 million cells), graph
//!   2,000,000 edges -> 2,000 entries.

mod prop_support;

use prop_support::unit;
use std::time::{Duration, Instant};
use unicel_lib::core::cell::{Cell, CellValue};
use unicel_lib::core::formula::EvalValue;
use unicel_lib::core::table::{CellAddr, Sheet, SheetError};
use unicel_lib::core::units::Unit;
use unicel_lib::core::workbook::Workbook;

fn at(text: &str) -> CellAddr {
    CellAddr::parse(text).unwrap()
}

/// Columns in `A1:ZZZ9999` and its area.
const ZZZ: usize = 18_278;
const HUGE_AREA: usize = ZZZ * 9_999;

/// A sheet of about a hundred cells inside `A1:E30`, with gaps, mixed
/// units, a second dimension, text, empty text, a stored empty cell and a
/// cell in error. Returns the sheet and the number of cells that are not
/// blank (blank: missing, stored empty, or empty text).
fn sample() -> (Sheet, usize) {
    let mut sheet = Sheet::new();
    let mut put = |addr: &str, cell: Cell| sheet.set(at(addr), cell).unwrap();
    let mut filled = 0;
    for row in 1..=30usize {
        // Sorted keys in A, with gaps at rows 7 and 15.
        if row != 7 && row != 15 {
            put(
                &format!("A{row}"),
                Cell::new(row as f64, Unit::dimensionless()),
            );
            filled += 1;
        }
        // Lengths in B, alternating metres and centimetres; a text cell and
        // a stored empty cell.
        match row {
            20 => {
                put("B20", Cell::with_text("n/a"));
                filled += 1;
            }
            25 => put("B25", Cell::empty()),
            _ if row % 2 == 0 => {
                put(&format!("B{row}"), Cell::new(row as f64, unit("m")));
                filled += 1;
            }
            _ => {
                put(
                    &format!("B{row}"),
                    Cell::new(row as f64 * 100.0, unit("cm")),
                );
                filled += 1;
            }
        }
        // Times in C for the first ten rows: a second dimension.
        if row <= 10 {
            put(&format!("C{row}"), Cell::new(row as f64, unit("s")));
            filled += 1;
        }
        // Labels in D, then one empty text.
        if row <= 12 {
            put(&format!("D{row}"), Cell::with_text(format!("item {row}")));
            filled += 1;
        } else if row == 13 {
            put("D13", Cell::with_text(""));
        }
    }
    put("E5", Cell::with_formula("=1/0"));
    put("E9", Cell::new(2.5, unit("km")));
    filled += 2;
    sheet.recalculate(&[at("E5")]).unwrap();
    (sheet, filled)
}

/// A comparable outcome: value, canonical unit and warning, or the error.
fn outcome(sheet: &Sheet, formula: &str) -> Result<(String, String, Option<String>), String> {
    sheet
        .evaluate_formula_result(formula, None)
        .map(|result| {
            let value = match result.value {
                EvalValue::Number(n) => format!("{n:?}"),
                EvalValue::Text(t) => format!("{t:?}"),
                EvalValue::Boolean(b) => format!("{b}"),
            };
            (value, result.unit.canonical().to_string(), result.warning)
        })
        .map_err(|e| e.to_string())
}

/// Formulas over the data, with `{R}` a whole table (`A1:E30` tight,
/// `A1:ZZZ9999` huge) and `{A}`..`{D}` one column (`A1:A30` tight,
/// `A1:A999999` huge). Each must give the same result both ways.
const SAME_EITHER_WAY: &[&str] = &[
    // Aggregates
    "=SUM({R})",
    "=SUM({B}, {C})",
    "=AVERAGE({B})",
    "=COUNT({R})",
    "=COUNTA({R})",
    "=MIN({B})",
    "=MAX({R})",
    "=PRODUCT({C})",
    "=SUMSQ({B})",
    // Statistics
    "=MEDIAN({B})",
    "=MODE({A}, {C})",
    "=STDEV({B})",
    "=VAR({B})",
    "=STDEV.P({A})",
    "=VAR.P({A})",
    "=LARGE({B}, 3)",
    "=SMALL({R}, 4)",
    "=RANK(12, {A})",
    "=PERCENTILE({B}, 0.3)",
    "=QUARTILE({B}, 1)",
    "=GEOMEAN({A})",
    "=CORREL({A}, {B})",
    "=SLOPE({B}, {A})",
    "=INTERCEPT({B}, {A})",
    "=FORECAST(3, {B}, {A})",
    // Conditional aggregates, blanks included in the criteria
    "=SUMIF({B}, \">5m\")",
    "=SUMIF({A}, \">3\", {B})",
    "=SUMIF({D}, \"item*\", {B})",
    "=COUNTIF({R}, \">10\")",
    "=COUNTIFS({A}, \">2\", {B}, \"<20m\")",
    "=AVERAGEIF({A}, \"<10\", {B})",
    "=AVERAGEIFS({B}, {A}, \">5\", {D}, \"<>\")",
    "=MAXIFS({B}, {A}, \"<12\")",
    "=MINIFS({B}, {A}, \">12\")",
    // Positions: lookups and products
    "=MATCH(12, {A}, 0)",
    "=MATCH(14.5, {A}, 1)",
    "=MATCH(\"item 1?\", {D}, 0)",
    "=VLOOKUP(12, {R}, 2, FALSE)",
    "=VLOOKUP(15.5, {R}, 2)",
    "=VLOOKUP(\"item 3\", D1:E30, 2, FALSE)",
    "=HLOOKUP(\"item 1\", {R}, 2, FALSE)",
    "=INDEX({R}, 12, 2)",
    "=INDEX({B}, 25)",
    "=XLOOKUP(12, {A}, {B})",
    "=XLOOKUP(99, {A}, {B}, \"none\")",
    "=XLOOKUP(11.5, {A}, {B}, \"none\", 1)",
    "=XLOOKUP(\"item*\", {D}, {A}, \"none\", 2, -1)",
    "=SUMPRODUCT({A}, {B})",
    // Text joins: in order, the error cell in E5 fails the call
    "=CONCAT({D})",
    "=CONCAT({R})",
    "=TEXTJOIN(\", \", TRUE, {D})",
    "=TEXTJOIN(\"\", FALSE, {B})",
    "=TEXTJOIN(\"-\", TRUE, {R})",
];

fn expand(formula: &str, huge: bool) -> String {
    let (table, last_row) = if huge {
        ("A1:ZZZ9999", 999_999)
    } else {
        ("A1:E30", 30)
    };
    let mut text = formula.replace("{R}", table);
    for col in ["A", "B", "C", "D"] {
        text = text.replace(&format!("{{{col}}}"), &format!("{col}1:{col}{last_row}"));
    }
    // VLOOKUP over D:E is anchored at D1; widen it too.
    if huge {
        text = text.replace("D1:E30", "D1:ZZZ9999");
    }
    text
}

#[test]
fn every_function_family_reads_a_huge_sparse_range_like_the_tight_one() {
    let (sheet, _) = sample();
    let started = Instant::now();
    let mut succeeded = 0;
    for formula in SAME_EITHER_WAY {
        let (tight, huge) = (expand(formula, false), expand(formula, true));
        let expected = outcome(&sheet, &tight);
        let actual = outcome(&sheet, &huge);
        assert_eq!(actual, expected, "{huge} differs from {tight}");
        succeeded += usize::from(expected.is_ok());
    }
    // Most of the formulas compute something, so the comparison means
    // something; the warning case is covered.
    assert!(succeeded >= SAME_EITHER_WAY.len() - 2, "{succeeded}");
    let warned = outcome(&sheet, &expand("=SUM({B}, {C})", true)).unwrap();
    assert!(warned.2.is_some(), "mixing lengths and times warns");
    let joined = outcome(&sheet, &expand("=CONCAT({R})", true));
    assert!(joined.unwrap_err().contains("error"), "E5 holds an error");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "{} huge-range formulas took {elapsed:?}",
        SAME_EITHER_WAY.len()
    );
}

#[test]
fn blanks_in_a_huge_range_are_counted_without_visiting_them() {
    let (sheet, filled) = sample();
    let blanks = (HUGE_AREA - filled) as f64;
    let number = |formula: &str| match sheet.evaluate_formula(formula).unwrap().0 {
        CellValue::Number(n) => n,
        other => panic!("{formula} gave {other:?}"),
    };
    let started = Instant::now();
    assert_eq!(number("=COUNTBLANK(A1:ZZZ9999)"), blanks);
    assert_eq!(number("=COUNTIF(A1:ZZZ9999, \"\")"), blanks);
    assert_eq!(
        number("=COUNTIF(A1:ZZZ9999, \"<>\")"),
        filled as f64,
        "not blank"
    );
    // COUNTA counts the empty text in D13, as Excel does.
    assert_eq!(number("=COUNTA(A1:ZZZ9999)"), (filled + 1) as f64);
    // Every position is blank in every criteria range outside the data.
    assert_eq!(
        number("=COUNTIFS(A1:ZZZ9999, \"\", A1:ZZZ9999, \"\")"),
        blanks
    );
    // The tight rectangle agrees with counting by hand: 150 positions.
    assert_eq!(number("=COUNTBLANK(A1:E30)"), (150 - filled) as f64);
    // A blank found by INDEX far from the data is 0, as in Excel.
    assert_eq!(number("=INDEX(A1:ZZZ9999, 9000, 18000)"), 0.0);
    assert_eq!(
        number("=ROWS(A1:ZZZ9999) * COLUMNS(A1:ZZZ9999)"),
        HUGE_AREA as f64
    );
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn textjoin_keeps_every_blank_between_delimiters() {
    let (sheet, _) = sample();
    // Within the limit: one part per position, blanks empty.
    let text = |formula: &str| match sheet.evaluate_formula(formula).unwrap().0 {
        CellValue::Text(t) => t,
        other => panic!("{formula} gave {other:?}"),
    };
    let mut expected: Vec<String> = (1..=12).map(|r| format!("item {r}")).collect();
    expected.extend(std::iter::repeat_n(String::new(), 40 - 12));
    assert_eq!(text("=TEXTJOIN(\",\", FALSE, D1:D40)"), expected.join(","));
    // Two columns, row by row.
    assert_eq!(
        text("=TEXTJOIN(\"|\", FALSE, C9:D11)"),
        "9 s|item 9|10 s|item 10||item 11"
    );
    // Over the huge range the delimiters alone exceed the text limit, and
    // the call fails at once instead of building 182 million parts.
    let started = Instant::now();
    let error = sheet
        .evaluate_formula("=TEXTJOIN(\",\", FALSE, A1:A999999)")
        .unwrap_err()
        .to_string();
    assert!(error.contains("longer than"), "{error}");
    let error = sheet
        .evaluate_formula("=TEXTJOIN(\",\", FALSE, A1:D9999)")
        .unwrap_err()
        .to_string();
    assert!(error.contains("longer than"), "{error}");
    // With no delimiter, blanks add nothing.
    assert_eq!(
        text("=TEXTJOIN(\"\", FALSE, D1:D999999)"),
        text("=CONCAT(D1:D12)")
    );
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_formula_over_a_huge_range_is_entered_evaluated_and_recalculated_quickly() {
    let (mut sheet, _) = sample();
    // A formula outside the range (ZZZZ is past ZZZ).
    let formula = at("ZZZZ1");
    let bound = Duration::from_secs(1);

    let started = Instant::now();
    sheet
        .set(formula.clone(), Cell::with_formula("=SUM(A1:ZZZ9999)"))
        .unwrap();
    let entered = started.elapsed();
    assert!(entered < bound, "entering took {entered:?}");
    assert!(sheet.dependency_edge_count() <= 2, "one rectangle");

    let started = Instant::now();
    sheet.recalculate(std::slice::from_ref(&formula)).unwrap();
    let evaluated = started.elapsed();
    assert!(evaluated < bound, "evaluating took {evaluated:?}");
    let before = sheet.get(&formula).unwrap().as_number().unwrap();

    // An edit far inside the range, in a cell that did not exist.
    let started = Instant::now();
    sheet
        .set(at("ZZA9000"), Cell::new(1000.0, Unit::dimensionless()))
        .unwrap();
    sheet.recalculate(&[at("ZZA9000")]).unwrap();
    let recalculated = started.elapsed();
    assert!(recalculated < bound, "recalculating took {recalculated:?}");
    let after = sheet.get(&formula).unwrap().as_number().unwrap();
    assert_eq!(after, before + 1000.0);

    // Structural edits move the range with the data and keep the value.
    let started = Instant::now();
    sheet.insert_row_before(1).unwrap();
    let moved = at("ZZZZ2");
    assert_eq!(
        sheet.get(&moved).unwrap().formula(),
        Some("=SUM(A2:ZZZ10000)")
    );
    sheet.recalculate(std::slice::from_ref(&moved)).unwrap();
    assert_eq!(sheet.get(&moved).unwrap().as_number(), Some(after));
    sheet.delete_row(1).unwrap();
    sheet.recalculate(std::slice::from_ref(&formula)).unwrap();
    assert_eq!(
        sheet.get(&formula).unwrap().formula(),
        Some("=SUM(A1:ZZZ9999)")
    );
    assert_eq!(sheet.get(&formula).unwrap().as_number(), Some(after));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn many_formulas_over_one_column_recalculate_after_one_edit() {
    let mut sheet = Sheet::new();
    for row in 1..=1000 {
        sheet
            .set(
                CellAddr::new("A", row),
                Cell::new(1.0, Unit::dimensionless()),
            )
            .unwrap();
    }
    let formulas: Vec<CellAddr> = (1..=2000).map(|row| CellAddr::new("C", row)).collect();

    let started = Instant::now();
    for addr in &formulas {
        sheet
            .set(addr.clone(), Cell::with_formula("=SUM(A1:A1000)"))
            .unwrap();
    }
    let entered = started.elapsed();
    // One rectangle per formula, instead of 1,000 edges each.
    assert_eq!(sheet.dependency_edge_count(), 2000);
    // Was 11 s in a debug build; now well under a tenth of that.
    assert!(
        entered < Duration::from_secs(3),
        "entering took {entered:?}"
    );

    sheet.recalculate(&formulas).unwrap();
    assert_eq!(sheet.get(&at("C2000")).unwrap().as_number(), Some(1000.0));

    let started = Instant::now();
    sheet
        .set(at("A500"), Cell::new(11.0, Unit::dimensionless()))
        .unwrap();
    sheet.recalculate(&[at("A500")]).unwrap();
    let recalculated = started.elapsed();
    for addr in &formulas {
        assert_eq!(sheet.get(addr).unwrap().as_number(), Some(1010.0), "{addr}");
    }
    // Evaluating the 2,000 sums reads 2 million cells (2.7 s in a debug
    // build); finding what to recalculate is about 12 ms of it.
    assert!(
        recalculated < Duration::from_secs(15),
        "recalculating took {recalculated:?}"
    );
}

#[test]
fn editing_an_empty_cell_inside_a_range_updates_the_formula() {
    let mut workbook = Workbook::new("Ranges");
    workbook
        .set_cell(0, at("A1"), Cell::new(1.0, unit("m")))
        .unwrap();
    workbook
        .set_cell(0, at("B1"), Cell::with_formula("=SUM(A1:A100000)"))
        .unwrap();
    workbook
        .set_cell(0, at("C1"), Cell::with_formula("=B1 * 2"))
        .unwrap();
    let value = |workbook: &Workbook, addr: &str| {
        let cell = workbook.active_sheet().get(&at(addr)).unwrap();
        (
            cell.as_number(),
            cell.storage_unit().canonical().to_string(),
        )
    };
    assert_eq!(value(&workbook, "C1"), (Some(2.0), "m".to_string()));

    // A50000 did not exist when the formula was entered.
    workbook
        .set_cell(0, at("A50000"), Cell::new(300.0, unit("cm")))
        .unwrap();
    assert_eq!(value(&workbook, "B1"), (Some(4.0), "m".to_string()));
    assert_eq!(value(&workbook, "C1"), (Some(8.0), "m".to_string()));

    // A cell just outside the range does not count.
    workbook
        .set_cell(0, at("A100001"), Cell::new(1.0, unit("m")))
        .unwrap();
    assert_eq!(value(&workbook, "B1"), (Some(4.0), "m".to_string()));
}

#[test]
fn a_range_that_includes_its_own_cell_is_a_circular_reference() {
    let mut sheet = Sheet::new();
    sheet
        .set(at("A1"), Cell::new(1.0, Unit::dimensionless()))
        .unwrap();
    let circular =
        |result: Result<(), SheetError>| matches!(result, Err(SheetError::CircularReference(_)));

    assert!(circular(
        sheet.set(at("A2"), Cell::with_formula("=SUM(A1:A3)"))
    ));
    assert!(sheet.get(&at("A2")).is_none(), "rejected, nothing stored");
    assert!(circular(
        sheet.set(at("ZZZ5000"), Cell::with_formula("=SUM(A1:ZZZ9999)"))
    ));

    // Through another formula: B1 reads the range, then A2 reads B1.
    sheet
        .set(at("B1"), Cell::with_formula("=SUM(A1:A3)"))
        .unwrap();
    assert!(circular(sheet.set(at("A2"), Cell::with_formula("=B1 * 2"))));
    // And the other way round: a range that reaches a formula that reads it.
    sheet.set(at("C7"), Cell::with_formula("=B1 + 1")).unwrap();
    assert!(circular(
        sheet.set(at("B1"), Cell::with_formula("=SUM(C1:C9)"))
    ));
    // The rejected formula left B1's dependencies as they were.
    sheet
        .set(at("A3"), Cell::new(5.0, Unit::dimensionless()))
        .unwrap();
    sheet.recalculate(&[at("A3")]).unwrap();
    assert_eq!(sheet.get(&at("B1")).unwrap().as_number(), Some(6.0));
    assert_eq!(sheet.get(&at("C7")).unwrap().as_number(), Some(7.0));

    // Loading a file with such a cycle keeps the cell and marks it.
    let mut loaded = Sheet::new();
    loaded.set_deferred(at("A1"), Cell::new(1.0, Unit::dimensionless()));
    loaded.set_deferred(at("A2"), Cell::with_formula("=SUM(A1:A3)"));
    let problems = loaded.rebuild_dependencies_with_named_ranges(None);
    assert_eq!(problems.len(), 1);
    assert_eq!(loaded.circular_cells(), vec![at("A2")]);
}
