mod excel_support;

use excel_support::{assert_fidelity, cell, formula_of, recalculate};
use std::env;
use std::fs;
use unicel_lib::core::cell::Cell;
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::Unit;
use unicel_lib::core::workbook::Workbook;
use unicel_lib::formats::excel::{export_to_excel, plan_export, ExportValue};

#[test]
fn test_excel_export_string_concatenation() {
    // Create a workbook with string concatenation formulas
    let mut workbook = Workbook::new("String Concat Test");

    let sheet = workbook.active_sheet_mut();

    // Add some test cells with string concatenation
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::with_formula(r#"="Hello" + " world""#),
        )
        .unwrap();

    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::with_formula(r#"="Count: " + B2"#),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 2),
            Cell::new(42.0, Unit::dimensionless()),
        )
        .unwrap();

    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::with_formula(r#"="Total: " + B3 + " items""#),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 3),
            Cell::new(100.0, Unit::dimensionless()),
        )
        .unwrap();

    // Add a numeric addition formula (should NOT convert to CONCATENATE)
    sheet
        .set(CellAddr::new("A", 4), Cell::with_formula("=B4 + C4"))
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 4),
            Cell::new(10.0, Unit::dimensionless()),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("C", 4),
            Cell::new(20.0, Unit::dimensionless()),
        )
        .unwrap();

    // Text joined with + becomes Excel's & (not CONCATENATE, and never +,
    // which Excel would reject with #VALUE!); numbers still add.
    recalculate(&mut workbook);
    let plan = plan_export(&workbook);
    let tally = assert_fidelity(&plan);
    assert_eq!(tally.values, 0, "{tally:?}");
    assert_eq!(formula_of(&plan, 0, "A1"), r#""Hello"&" world""#);
    assert_eq!(formula_of(&plan, 0, "A2"), r#""Count: "&C2"#);
    assert_eq!(formula_of(&plan, 0, "A3"), r#""Total: "&C3&" items""#);
    assert_eq!(formula_of(&plan, 0, "A4"), "C4+E4");
    assert_eq!(
        cell(&plan, 0, "A3").value,
        ExportValue::Text("Total: 100 items".into())
    );
    assert_eq!(cell(&plan, 0, "A4").value, ExportValue::Number(30.0));

    // Export to Excel
    let temp_file = env::temp_dir().join(format!(
        "test_string_concatenation_{}.xlsx",
        std::process::id()
    ));
    export_to_excel(&workbook, temp_file.to_str().unwrap()).expect("Export failed");

    // Verify the file was created
    assert!(fs::metadata(&temp_file).is_ok());

    // Clean up
    fs::remove_file(&temp_file).ok();
}

#[test]
fn test_excel_export_mixed_concatenation() {
    // Create a workbook with mixed formulas
    let mut workbook = Workbook::new("Mixed Test");

    let sheet = workbook.active_sheet_mut();

    // String + cell reference
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::with_formula(r#"="Result: " + B1"#),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 1),
            Cell::new(2.75, Unit::dimensionless()),
        )
        .unwrap();

    // Cell reference + string
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::with_formula(r#"=B2 + " meters""#),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 2),
            Cell::new(
                100.0,
                Unit::simple("m", unicel_lib::core::units::BaseDimension::Length),
            ),
        )
        .unwrap();

    // Multiple concatenations
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::with_formula(r#"="The" + " " + "answer""#),
        )
        .unwrap();

    recalculate(&mut workbook);
    let plan = plan_export(&workbook);
    let tally = assert_fidelity(&plan);
    assert_eq!(tally.values, 0, "{tally:?}");
    assert_eq!(formula_of(&plan, 0, "A1"), r#""Result: "&C1"#);
    // Unicel shows the number with its unit, so the export appends it.
    assert_eq!(formula_of(&plan, 0, "A2"), r#"C2&" m"&" meters""#);
    assert_eq!(
        cell(&plan, 0, "A2").value,
        ExportValue::Text("100 m meters".into())
    );
    assert_eq!(formula_of(&plan, 0, "A3"), r#""The"&" "&"answer""#);

    // Export to Excel
    let temp_file = env::temp_dir().join(format!(
        "test_mixed_concatenation_{}.xlsx",
        std::process::id()
    ));
    export_to_excel(&workbook, temp_file.to_str().unwrap()).expect("Export failed");

    // Verify the file was created
    assert!(fs::metadata(&temp_file).is_ok());

    // Clean up
    fs::remove_file(&temp_file).ok();
}
