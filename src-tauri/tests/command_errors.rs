//! Command errors: every failure has a stable kind and keeps the message the
//! UI showed before; a panic while the state is locked does not take every
//! later command down with it; saving and exporting report I/O failures.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use unicel_lib::commands::workbook::{
    create_named_range_impl, create_workbook_impl, export_to_excel_impl, get_named_range_impl,
    get_recent_files_impl, get_sheet_cells_impl, get_workbook_info_impl, load_workbook_impl,
    rename_sheet_impl, save_workbook_impl, set_active_sheet_impl, set_cell_impl,
    set_display_mode_impl, AppState,
};
use unicel_lib::commands::{CommandError, ErrorKind};
use unicel_lib::formats::excel::ExcelError;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "unicel_command_errors_{}_{}",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn with_workbook() -> AppState {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    state
}

fn json(error: &CommandError) -> String {
    serde_json::to_string(error).unwrap()
}

/// Make the state's workbook lock poisoned, as a panic inside a command
/// would.
fn poison(state: &AppState) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        state.with_workbook_mut(|_| -> Result<(), CommandError> {
            panic!("simulated bug while the workbook is locked")
        })
    }));
    assert!(result.is_err());
}

#[test]
fn every_kind_serialises_to_a_stable_object() {
    let dir = temp_dir("kinds");
    let state = AppState::default();

    let no_workbook = get_workbook_info_impl(&state).unwrap_err();
    create_workbook_impl(&state, "t".into()).unwrap();

    let invalid_address = set_cell_impl(&state, None, "1A".into(), "5".into()).unwrap_err();
    let invalid_input = set_display_mode_impl(&state, "Bogus".into()).unwrap_err();
    let circular = set_cell_impl(&state, None, "A1".into(), "=A1 + 1".into()).unwrap_err();
    create_named_range_impl(&state, "price".into(), 0, "B1".into()).unwrap();
    let name_exists = create_named_range_impl(&state, "price".into(), 0, "B2".into()).unwrap_err();
    let name_not_found = get_named_range_impl(&state, "nope".into()).unwrap_err();
    unicel_lib::commands::add_sheet_impl(&state).unwrap();
    let sheet_exists = rename_sheet_impl(&state, 1, "sheet1".into()).unwrap_err();
    let sheet_not_found = set_active_sheet_impl(&state, 9).unwrap_err();
    let io = CommandError::from(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "no such file",
    ));
    let not_json = dir.join("not_json.usheet");
    std::fs::write(&not_json, "not json").unwrap();
    let file_format =
        load_workbook_impl(&state, not_json.to_string_lossy().into_owned()).unwrap_err();
    let export = CommandError::from(ExcelError::ExportFailed("no sheets".into()));
    poison(&state);
    let internal = get_workbook_info_impl(&state).unwrap_err();

    let all = [
        (
            no_workbook,
            r#"{"kind":"no_workbook","message":"No workbook loaded"}"#,
        ),
        (
            invalid_address,
            r#"{"kind":"invalid_address","message":"Invalid cell reference: 1A"}"#,
        ),
        (
            invalid_input,
            r#"{"kind":"invalid_input","message":"Invalid display mode: Bogus"}"#,
        ),
        (
            circular,
            r#"{"kind":"circular_reference","message":"Circular reference detected involving cell A1"}"#,
        ),
        (
            name_exists,
            r#"{"kind":"name_exists","message":"Named range already exists: price"}"#,
        ),
        (
            name_not_found,
            r#"{"kind":"name_not_found","message":"Named range not found: nope"}"#,
        ),
        (
            sheet_exists,
            r#"{"kind":"sheet_exists","message":"Sheet name already exists: sheet1"}"#,
        ),
        (
            sheet_not_found,
            r#"{"kind":"sheet_not_found","message":"Invalid sheet index: 9"}"#,
        ),
        (io, r#"{"kind":"io","message":"no such file"}"#),
        (
            file_format,
            r#"{"kind":"file_format","message":"JSON serialization error: expected ident at line 1 column 2"}"#,
        ),
        (
            export,
            r#"{"kind":"export","message":"Failed to export to Excel: Excel export failed: no sheets"}"#,
        ),
        (
            internal,
            r#"{"kind":"internal","message":"The open workbook is unavailable after an internal error; create or open a workbook to continue"}"#,
        ),
    ];

    for (error, expected) in &all {
        assert_eq!(json(error), *expected);
    }
    let kinds: Vec<ErrorKind> = all.iter().map(|(e, _)| e.kind).collect();
    assert_eq!(kinds, ErrorKind::ALL, "one error of each kind, in order");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_message_is_the_display_text() {
    let error = get_workbook_info_impl(&AppState::default()).unwrap_err();
    assert_eq!(error.to_string(), "No workbook loaded");
    assert_eq!(error.kind, ErrorKind::NoWorkbook);
}

#[test]
fn a_panic_under_the_lock_becomes_an_internal_error_and_new_recovers() {
    let state = with_workbook();
    set_cell_impl(&state, None, "A1".into(), "5".into()).unwrap();
    poison(&state);

    for error in [
        get_workbook_info_impl(&state).map(|_| ()).unwrap_err(),
        get_sheet_cells_impl(&state, None).map(|_| ()).unwrap_err(),
        set_cell_impl(&state, None, "A2".into(), "1".into())
            .map(|_| ())
            .unwrap_err(),
        save_workbook_impl(&state, "unused.usheet".into()).unwrap_err(),
    ] {
        assert_eq!(error.kind, ErrorKind::Internal, "{error:?}");
    }
    // Other state is not affected.
    assert!(get_recent_files_impl(&state).unwrap().is_empty());

    // Creating (or loading) a workbook replaces everything behind the lock
    // and makes the session usable again.
    create_workbook_impl(&state, "fresh".into()).unwrap();
    assert_eq!(get_workbook_info_impl(&state).unwrap().name, "fresh");
    set_cell_impl(&state, None, "A1".into(), "7".into()).unwrap();
}

#[test]
fn io_failures_are_io_and_leave_the_workbook_unsaved() {
    let dir = temp_dir("io");
    let state = with_workbook();
    set_cell_impl(&state, None, "A1".into(), "5 m".into()).unwrap();

    let missing_dir = dir.join("no_such_dir").join("book.usheet");
    let error = save_workbook_impl(&state, missing_dir.to_string_lossy().into_owned()).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Io, "{error:?}");
    assert!(get_workbook_info_impl(&state).unwrap().is_dirty);
    assert_eq!(
        unicel_lib::commands::get_current_file_impl(&state).unwrap(),
        None
    );

    let error = load_workbook_impl(
        &state,
        dir.join("missing.usheet").to_string_lossy().into_owned(),
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Io, "{error:?}");

    let missing_xlsx = dir.join("no_such_dir").join("book.xlsx");
    let error =
        export_to_excel_impl(&state, missing_xlsx.to_string_lossy().into_owned()).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Io, "{error:?}");
    assert!(error.message.starts_with("Failed to export to Excel: "));

    // And the happy paths still work.
    let good = dir.join("book.usheet");
    save_workbook_impl(&state, good.to_string_lossy().into_owned()).unwrap();
    assert!(!get_workbook_info_impl(&state).unwrap().is_dirty);
    let xlsx = dir.join("book.xlsx");
    export_to_excel_impl(&state, xlsx.to_string_lossy().into_owned()).unwrap();
    assert!(xlsx.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_load_keeps_the_open_workbook() {
    let dir = temp_dir("failed_load");
    let state = with_workbook();
    set_cell_impl(&state, None, "A1".into(), "5".into()).unwrap();
    let bad = dir.join("bad.usheet");
    std::fs::write(&bad, r#"{"version": "9.0"}"#).unwrap();
    let error = load_workbook_impl(&state, bad.to_string_lossy().into_owned()).unwrap_err();
    assert_eq!(error.kind, ErrorKind::FileFormat, "{error:?}");
    assert_eq!(get_sheet_cells_impl(&state, None).unwrap().len(), 1);
    assert!(get_recent_files_impl(&state).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
