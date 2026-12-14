//! `export_to_excel_folder`: the Excel export a platform without a save
//! dialog (iOS) writes into a folder of its own. The shell names the folder
//! through `AppState::with_export_folder`; these tests give it explicit
//! folders under the system temp directory.

use std::path::PathBuf;
use unicel_app::{AppState, CommandError, ErrorKind};

/// A folder for one test, removed first so each run starts empty. The hook
/// is a plain `fn`, so each test has its own.
fn folder(tag: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!(
            "unicel_export_folder_{}_{}",
            tag,
            std::process::id()
        ))
        .join("Unicel")
        .join("Exports")
}

fn clean(tag: &str) -> PathBuf {
    let dir = folder(tag);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap());
    dir
}

fn writes_folder() -> Result<Option<PathBuf>, CommandError> {
    Ok(Some(folder("writes")))
}

fn replaces_folder() -> Result<Option<PathBuf>, CommandError> {
    Ok(Some(folder("replaces")))
}

fn blocked_folder() -> Result<Option<PathBuf>, CommandError> {
    Ok(Some(folder("blocked")))
}

fn unused_folder() -> Result<Option<PathBuf>, CommandError> {
    Ok(Some(folder("unused")))
}

fn failing_folder() -> Result<Option<PathBuf>, CommandError> {
    Err(CommandError::new(ErrorKind::Io, "No documents folder"))
}

fn is_xlsx(path: &str) -> bool {
    std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"PK"))
}

fn state_with(folder: unicel_app::ExportFolder, name: &str) -> AppState {
    let state = AppState::new().with_export_folder(folder);
    state.create_workbook(name.to_string()).unwrap();
    state
        .set_cell(None, "A1".into(), "5 m".into(), None)
        .unwrap();
    state
}

#[test]
fn exports_into_the_folder_named_after_the_workbook() {
    let dir = clean("writes");
    let state = state_with(writes_folder, "Trip: costs/2027");
    let history = state.get_history_state().unwrap();
    let dirty = state.get_workbook_info().unwrap().is_dirty;

    let exported = state.export_to_excel_folder().unwrap();

    assert_eq!(exported.file_name, "Trip_ costs_2027.xlsx");
    assert_eq!(PathBuf::from(&exported.path), dir.join(&exported.file_name));
    assert!(
        is_xlsx(&exported.path),
        "{} is not an xlsx file",
        exported.path
    );
    // Exporting is not an edit: no undo step, the unsaved flag unchanged.
    assert_eq!(state.get_history_state().unwrap(), history);
    assert_eq!(state.get_workbook_info().unwrap().is_dirty, dirty);
}

#[test]
fn exporting_again_replaces_the_earlier_export() {
    let dir = clean("replaces");
    let state = state_with(replaces_folder, "Budget");

    let first = state.export_to_excel_folder().unwrap();
    let first_size = std::fs::metadata(&first.path).unwrap().len();
    for row in 2..60 {
        state
            .set_cell(None, format!("A{row}"), format!("{row} kg"), None)
            .unwrap();
    }
    let second = state.export_to_excel_folder().unwrap();

    assert_eq!(first, second);
    let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(files.len(), 1, "one file per workbook name");
    assert!(std::fs::metadata(&second.path).unwrap().len() > first_size);
}

#[test]
fn without_an_export_folder_it_is_invalid_input() {
    let state = AppState::new();
    state.create_workbook("Book".into()).unwrap();
    let err = state.export_to_excel_folder().unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
}

#[test]
fn needs_a_workbook() {
    let dir = clean("unused");
    let state = AppState::new().with_export_folder(unused_folder);
    let err = state.export_to_excel_folder().unwrap_err();
    assert_eq!(err.kind, ErrorKind::NoWorkbook);
    assert!(!dir.exists(), "nothing is created without a workbook");
}

#[test]
fn the_shells_folder_error_is_passed_on() {
    let state = state_with(failing_folder, "Book");
    let err = state.export_to_excel_folder().unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(err.message, "No documents folder");
}

#[test]
fn a_folder_that_cannot_be_created_is_an_io_error() {
    let dir = clean("blocked");
    // A file where the `Unicel` folder should be.
    std::fs::create_dir_all(dir.parent().unwrap().parent().unwrap()).unwrap();
    std::fs::write(dir.parent().unwrap(), "not a folder").unwrap();
    let state = state_with(blocked_folder, "Book");

    let err = state.export_to_excel_folder().unwrap_err();

    assert_eq!(err.kind, ErrorKind::Io);
    assert!(err.message.contains("export folder"), "{}", err.message);
}
