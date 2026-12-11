//! Workbook invariants: unique sheet names, safe example-file lookups,
//! valid currency rates.

use unicel_lib::commands::workbook::{
    add_sheet_impl, create_workbook_impl, delete_sheet_impl, get_workbook_info_impl,
    rename_sheet_impl, set_currency_rate_impl, update_unit_preferences_impl,
    validate_example_filename, AppState,
};
use unicel_lib::core::settings::UnitPreferences;
use unicel_lib::core::workbook::{Workbook, WorkbookError};

#[test]
fn add_sheet_picks_a_free_default_name() {
    let mut wb = Workbook::new("t");
    wb.add_sheet(); // Sheet2
    wb.remove_sheet(0).unwrap(); // [Sheet2]
    let index = wb.add_sheet();
    assert_eq!(wb.sheet_names(), vec!["Sheet2", "Sheet3"]);
    assert_eq!(index, 1);

    // A user-named sheet that looks like a default name is skipped too.
    let mut wb = Workbook::new("t");
    wb.add_sheet_with_name("sheet2").unwrap();
    wb.add_sheet();
    assert_eq!(wb.sheet_names(), vec!["Sheet1", "sheet2", "Sheet3"]);
}

#[test]
fn duplicate_sheet_names_are_errors_ignoring_case() {
    let mut wb = Workbook::new("t");
    wb.add_sheet_with_name("Costs").unwrap();

    assert!(matches!(
        wb.add_sheet_with_name("COSTS"),
        Err(WorkbookError::SheetNameExists(_))
    ));
    assert!(matches!(
        wb.rename_sheet(0, "costs"),
        Err(WorkbookError::SheetNameExists(_))
    ));
    assert_eq!(wb.sheet_names(), vec!["Sheet1", "Costs"]);

    // A sheet may change the case of its own name.
    wb.rename_sheet(1, "COSTS").unwrap();
    assert_eq!(wb.sheet_names(), vec!["Sheet1", "COSTS"]);
    assert!(matches!(
        wb.rename_sheet(9, "x"),
        Err(WorkbookError::InvalidSheetIndex(9))
    ));
}

#[test]
fn the_sheet_commands_keep_names_unique() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    add_sheet_impl(&state).unwrap(); // Sheet2
    delete_sheet_impl(&state, 0).unwrap();
    add_sheet_impl(&state).unwrap();
    let names = get_workbook_info_impl(&state).unwrap().sheet_names;
    assert_eq!(names, vec!["Sheet2", "Sheet3"]);

    assert!(rename_sheet_impl(&state, 1, "sheet2".into()).is_err());
}

#[test]
fn example_file_names_must_be_bare_file_names() {
    assert!(validate_example_filename("aws_cost_estimator.usheet").is_ok());
    for bad in [
        "",
        ".",
        "..",
        "../secret.usheet",
        "a/b.usheet",
        "a\\b.usheet",
        "/etc/passwd",
        "C:evil.usheet",
        "x..usheet",
    ] {
        assert!(validate_example_filename(bad).is_err(), "{bad:?} accepted");
    }
}

#[test]
fn currency_rates_must_be_positive_and_finite() {
    let state = AppState::default();
    // The rates belong to the workbook.
    create_workbook_impl(&state, "t".into()).unwrap();
    for rate in [0.0, -1.5, f64::NAN, f64::INFINITY] {
        assert!(
            set_currency_rate_impl(&state, "CAD".into(), rate).is_err(),
            "{rate} accepted"
        );
    }
    set_currency_rate_impl(&state, "CAD".into(), 1.35).unwrap();

    let mut preferences = UnitPreferences::default();
    preferences.currency_rates.insert("BAD".into(), -2.0);
    assert!(update_unit_preferences_impl(&state, preferences).is_err());
}
