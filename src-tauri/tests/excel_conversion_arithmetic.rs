mod excel_support;

use excel_support::{assert_fidelity, cell, number};
use std::env;
use std::fs;
use unicel_lib::core::cell::Cell;
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::{BaseDimension, Unit};
use unicel_lib::core::workbook::Workbook;
use unicel_lib::formats::excel::{export_to_excel, plan_export};

/// Test that Excel export correctly captures conversion-aware arithmetic results
///
/// This test reproduces the bug where formulas involving cross-scale unit conversions
/// show incorrect results in Excel export. For example:
/// - 100 TB × 15 $/GB should export as 1,536,000 $ (with 1024 TB→GB conversion)
/// - 100 GB × 15 $/GB should export as 1,500 $
/// - 100 MB × 15 $/GB should export as 1.46484375 $ (with 1/1024 MB→GB conversion)
///
/// The export keeps them as formulas: the storage-unit scale is a named
/// factor on the Conversions sheet, so Excel recalculates to the same values.
#[test]
fn test_excel_export_conversion_arithmetic() {
    // Create a workbook with conversion-aware arithmetic
    let mut workbook = Workbook::new("Conversion Arithmetic Test");

    let sheet = workbook.active_sheet_mut();

    // Create storage units (TB, GB, MB for data; $/GB and $/GB*Month for costs)
    let tb_unit = Unit::simple("TB", BaseDimension::DigitalStorage);
    let gb_unit = Unit::simple("GB", BaseDimension::DigitalStorage);
    let mb_unit = Unit::simple("MB", BaseDimension::DigitalStorage);
    let dollar_per_gb = Unit::compound(
        "$/GB",
        vec![(BaseDimension::Currency, 1)],
        vec![(BaseDimension::DigitalStorage, 1)],
    );
    let dollar_per_gb_month = Unit::compound(
        "$/GB*Month",
        vec![(BaseDimension::Currency, 1)],
        vec![(BaseDimension::DigitalStorage, 1), (BaseDimension::Time, 1)],
    );

    // Row 1: Storage amounts
    sheet
        .set(CellAddr::new("A", 1), Cell::new(100.0, tb_unit.clone()))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 1), Cell::new(100.0, gb_unit.clone()))
        .unwrap();
    sheet
        .set(CellAddr::new("C", 1), Cell::new(100.0, mb_unit.clone()))
        .unwrap();

    // Row 2: Cost per GB
    sheet
        .set(
            CellAddr::new("D", 2),
            Cell::new(15.0, dollar_per_gb.clone()),
        )
        .unwrap();

    // Row 2 formulas: storage × cost per GB = total cost
    // Expected results:
    // - A1 (100 TB) * D2 (15 $/GB) = 1,536,000 $ (100 * 1024 * 15)
    // - B1 (100 GB) * D2 (15 $/GB) = 1,500 $ (100 * 15)
    // - C1 (100 MB) * D2 (15 $/GB) = 1.46484375 $ (100 / 1024 * 15)
    sheet
        .set(CellAddr::new("A", 2), Cell::with_formula("=A1*D2"))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 2), Cell::with_formula("=B1*D2"))
        .unwrap();
    sheet
        .set(CellAddr::new("C", 2), Cell::with_formula("=C1*D2"))
        .unwrap();

    // Row 3: Cost per GB per month
    sheet
        .set(CellAddr::new("D", 3), Cell::new(15.0, dollar_per_gb_month))
        .unwrap();

    // Row 3 formulas: storage × cost per GB per month = total cost per month
    // Expected results (same as row 2 but with /Month unit):
    // - 1,536,000 $/Month
    // - 1,500 $/Month
    // - 1.46484375 $/Month
    sheet
        .set(CellAddr::new("A", 3), Cell::with_formula("=A1*D3"))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 3), Cell::with_formula("=B1*D3"))
        .unwrap();
    sheet
        .set(CellAddr::new("C", 3), Cell::with_formula("=C1*D3"))
        .unwrap();

    // Recalculate all formulas to ensure they have evaluated values
    let formula_cells = vec![
        CellAddr::new("A", 2),
        CellAddr::new("B", 2),
        CellAddr::new("C", 2),
        CellAddr::new("A", 3),
        CellAddr::new("B", 3),
        CellAddr::new("C", 3),
    ];
    sheet.recalculate(&formula_cells).unwrap();

    // Verify the computed values BEFORE export
    let a2 = sheet.get(&CellAddr::new("A", 2)).unwrap();
    let b2 = sheet.get(&CellAddr::new("B", 2)).unwrap();
    let c2 = sheet.get(&CellAddr::new("C", 2)).unwrap();

    println!("Computed values before export:");
    println!("  A2 (100 TB * 15 $/GB): {:?}", a2.as_number());
    println!("  B2 (100 GB * 15 $/GB): {:?}", b2.as_number());
    println!("  C2 (100 MB * 15 $/GB): {:?}", c2.as_number());

    // These values should be correctly computed with unit conversions
    assert_eq!(
        a2.as_number(),
        Some(1_536_000.0),
        "A2: 100 TB * 15 $/GB should be 1,536,000 $ (with 1024 TB→GB conversion)"
    );
    assert_eq!(
        b2.as_number(),
        Some(1_500.0),
        "B2: 100 GB * 15 $/GB should be 1,500 $"
    );
    assert_eq!(
        c2.as_number(),
        Some(1.46484375),
        "C2: 100 MB * 15 $/GB should be 1.46484375 $ (with 1/1024 MB→GB conversion)"
    );

    // The plan: every product is a formula carrying the scale factor, and
    // recalculated with plain numbers it gives Unicel's value.
    let plan = plan_export(&workbook);
    let tally = assert_fidelity(&plan);
    assert_eq!(tally.formulas, 6, "{tally:?}");
    assert_eq!(tally.values, 0, "{tally:?}");
    let a2 = cell(&plan, 0, "A2").excel_formula().unwrap().to_string();
    assert!(a2.starts_with("A1*G2*"), "A2 exported as ={a2}");
    assert_eq!(cell(&plan, 0, "B2").excel_formula(), Some("C1*G2"));
    assert!(cell(&plan, 0, "C2")
        .excel_formula()
        .unwrap()
        .starts_with("E1*G2*"));
    assert_eq!(number(&plan, 0, "A2"), 1_536_000.0);
    assert_eq!(number(&plan, 0, "B2"), 1_500.0);
    assert_eq!(number(&plan, 0, "C2"), 1.46484375);
    assert!(!plan.conversions.is_empty());

    // Export to Excel
    let temp_file = env::temp_dir().join(format!(
        "test_conversion_arithmetic_{}.xlsx",
        std::process::id()
    ));
    export_to_excel(&workbook, temp_file.to_str().unwrap()).expect("Export failed");

    // Verify the file was created
    assert!(
        fs::metadata(&temp_file).is_ok(),
        "Excel file should be created"
    );

    // Clean up (comment out to keep the file for inspection)
    fs::remove_file(&temp_file).ok();
}

/// Test that the formulas compute correct values in Unicel before export
#[test]
fn test_conversion_arithmetic_values_in_unicel() {
    // Create a workbook and verify the computed values are correct
    let mut workbook = Workbook::new("Test");
    let sheet = workbook.active_sheet_mut();

    let tb_unit = Unit::simple("TB", BaseDimension::DigitalStorage);
    let gb_unit = Unit::simple("GB", BaseDimension::DigitalStorage);
    let mb_unit = Unit::simple("MB", BaseDimension::DigitalStorage);
    let dollar_per_gb = Unit::compound(
        "$/GB",
        vec![(BaseDimension::Currency, 1)],
        vec![(BaseDimension::DigitalStorage, 1)],
    );

    // Set up cells
    sheet
        .set(CellAddr::new("A", 1), Cell::new(100.0, tb_unit.clone()))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 1), Cell::new(100.0, gb_unit.clone()))
        .unwrap();
    sheet
        .set(CellAddr::new("C", 1), Cell::new(100.0, mb_unit.clone()))
        .unwrap();
    sheet
        .set(CellAddr::new("A", 2), Cell::new(15.0, dollar_per_gb))
        .unwrap();

    // Set formulas
    sheet
        .set(CellAddr::new("A", 3), Cell::with_formula("=A1*A2"))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 3), Cell::with_formula("=B1*A2"))
        .unwrap();
    sheet
        .set(CellAddr::new("C", 3), Cell::with_formula("=C1*A2"))
        .unwrap();

    sheet
        .recalculate(&[
            CellAddr::new("A", 3),
            CellAddr::new("B", 3),
            CellAddr::new("C", 3),
        ])
        .unwrap();

    let a3 = sheet.get(&CellAddr::new("A", 3)).unwrap();
    let b3 = sheet.get(&CellAddr::new("B", 3)).unwrap();
    let c3 = sheet.get(&CellAddr::new("C", 3)).unwrap();
    assert_eq!(
        a3.as_number(),
        Some(1_536_000.0),
        "100 TB * 15 $/GB should be 1,536,000"
    );
    assert_eq!(
        b3.as_number(),
        Some(1_500.0),
        "100 GB * 15 $/GB should be 1,500"
    );
    assert_eq!(
        c3.as_number(),
        Some(1.46484375),
        "100 MB * 15 $/GB should be ~1.465"
    );

    // And the export reproduces them.
    let plan = plan_export(&workbook);
    assert_fidelity(&plan);
    assert_eq!(number(&plan, 0, "A3"), 1_536_000.0);
    assert_eq!(number(&plan, 0, "C3"), 1.46484375);
}
