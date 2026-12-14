//! Command errors: every failure has a stable kind and keeps the message the
//! UI showed before; a panic while the state is locked does not take every
//! later command down with it; saving and exporting report I/O failures.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use unicel_app::AppState;
use unicel_app::{CommandError, ErrorKind};
use unicel_core::formats::excel::ExcelError;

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
    state.create_workbook("t".into()).unwrap();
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

    let no_workbook = state.get_workbook_info().unwrap_err();
    state.create_workbook("t".into()).unwrap();

    let invalid_address = state
        .set_cell(None, "1A".into(), "5".into(), None)
        .unwrap_err();
    let invalid_input = state.set_display_mode("Bogus".into()).unwrap_err();
    let circular = state
        .set_cell(None, "A1".into(), "=A1 + 1".into(), None)
        .unwrap_err();
    state
        .create_named_range("price".into(), 0, "B1".into())
        .unwrap();
    let name_exists = state
        .create_named_range("price".into(), 0, "B2".into())
        .unwrap_err();
    let name_not_found = state.get_named_range("nope".into()).unwrap_err();
    state.add_sheet().unwrap();
    let sheet_exists = state.rename_sheet(1, "sheet1".into()).unwrap_err();
    let sheet_not_found = state.set_active_sheet(9).unwrap_err();
    let io = CommandError::from(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "no such file",
    ));
    let not_json = dir.join("not_json.usheet");
    std::fs::write(&not_json, "not json").unwrap();
    let file_format = state
        .load_workbook(not_json.to_string_lossy().into_owned())
        .unwrap_err();
    let export = CommandError::from(ExcelError::ExportFailed("no sheets".into()));
    poison(&state);
    let internal = state.get_workbook_info().unwrap_err();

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
    let error = AppState::default().get_workbook_info().unwrap_err();
    assert_eq!(error.to_string(), "No workbook loaded");
    assert_eq!(error.kind, ErrorKind::NoWorkbook);
}

#[test]
fn a_panic_under_the_lock_becomes_an_internal_error_and_new_recovers() {
    let state = with_workbook();
    state.set_cell(None, "A1".into(), "5".into(), None).unwrap();
    poison(&state);

    for error in [
        state.get_workbook_info().map(|_| ()).unwrap_err(),
        state.get_sheet_cells(None).map(|_| ()).unwrap_err(),
        state
            .set_cell(None, "A2".into(), "1".into(), None)
            .map(|_| ())
            .unwrap_err(),
        state.save_workbook("unused.usheet".into()).unwrap_err(),
    ] {
        assert_eq!(error.kind, ErrorKind::Internal, "{error:?}");
    }
    // Other state is not affected.
    assert!(state.get_recent_files().unwrap().is_empty());

    // Creating (or loading) a workbook replaces everything behind the lock
    // and makes the session usable again.
    state.create_workbook("fresh".into()).unwrap();
    assert_eq!(state.get_workbook_info().unwrap().name, "fresh");
    state.set_cell(None, "A1".into(), "7".into(), None).unwrap();
}

#[test]
fn io_failures_are_io_and_leave_the_workbook_unsaved() {
    let dir = temp_dir("io");
    let state = with_workbook();
    state
        .set_cell(None, "A1".into(), "5 m".into(), None)
        .unwrap();

    let missing_dir = dir.join("no_such_dir").join("book.usheet");
    let error = state
        .save_workbook(missing_dir.to_string_lossy().into_owned())
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Io, "{error:?}");
    assert!(state.get_workbook_info().unwrap().is_dirty);
    assert_eq!(state.get_current_file().unwrap(), None);

    let error = state
        .load_workbook(dir.join("missing.usheet").to_string_lossy().into_owned())
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Io, "{error:?}");

    let missing_xlsx = dir.join("no_such_dir").join("book.xlsx");
    let error = state
        .export_to_excel(missing_xlsx.to_string_lossy().into_owned())
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Io, "{error:?}");
    assert!(error.message.starts_with("Failed to export to Excel: "));

    // And the happy paths still work.
    let good = dir.join("book.usheet");
    state
        .save_workbook(good.to_string_lossy().into_owned())
        .unwrap();
    assert!(!state.get_workbook_info().unwrap().is_dirty);
    let xlsx = dir.join("book.xlsx");
    state
        .export_to_excel(xlsx.to_string_lossy().into_owned())
        .unwrap();
    assert!(xlsx.exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_load_keeps_the_open_workbook() {
    let dir = temp_dir("failed_load");
    let state = with_workbook();
    state.set_cell(None, "A1".into(), "5".into(), None).unwrap();
    let bad = dir.join("bad.usheet");
    std::fs::write(&bad, r#"{"version": "9.0"}"#).unwrap();
    let error = state
        .load_workbook(bad.to_string_lossy().into_owned())
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::FileFormat, "{error:?}");
    assert_eq!(state.get_sheet_cells(None).unwrap().len(), 1);
    assert!(state.get_recent_files().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
