//! Undo and redo through the command layer: every undoable command goes back
//! and forth exactly; formulas are recalculated after a step; failed
//! commands, loads and saves leave the history as the rules say; the history
//! keeps the last 100 steps; and a random run of edits undoes to where it
//! started and redoes to where it ended.

use proptest::prelude::*;
use std::path::PathBuf;
use unicel_lib::commands::workbook::{
    add_sheet_impl, create_named_range_impl, create_workbook_impl, delete_column_impl,
    delete_named_range_impl, delete_row_impl, delete_sheet_impl, get_history_state_impl,
    get_unit_preferences_impl, insert_column_after_impl, insert_column_before_impl,
    insert_row_after_impl, insert_row_before_impl, load_workbook_impl, redo_impl,
    rename_named_range_impl, rename_sheet_impl, save_workbook_impl, set_active_sheet_impl,
    set_cell_as_typed_impl, set_cell_impl, set_column_width_impl, set_currency_rate_impl,
    set_display_mode_impl, set_metric_system_impl, set_row_height_impl, undo_impl,
    update_unit_preferences_impl, AppState, HistoryState,
};
use unicel_lib::commands::ErrorKind;
use unicel_lib::core::cell::CellValue;
use unicel_lib::core::settings::UnitPreferences;
use unicel_lib::core::workbook::Workbook;

// ---- a comparable picture of a whole workbook ----

/// One cell, field by field. Numbers are compared by their bits.
#[derive(Debug, Clone, PartialEq)]
struct CellPicture {
    address: String,
    value: String,
    storage_unit: String,
    display_unit: String,
    formula: Option<String>,
    warning: Option<String>,
    error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct SheetPicture {
    name: String,
    cells: Vec<CellPicture>,
    column_widths: Vec<(String, u64)>,
    row_heights: Vec<(usize, u64)>,
}

/// Everything a user can change in a workbook.
#[derive(Debug, Clone, PartialEq)]
struct Picture {
    name: String,
    sheets: Vec<SheetPicture>,
    active_sheet: usize,
    names: Vec<(String, usize, String)>,
    display_mode: String,
    preferences: UnitPreferences,
    auto_recalculate: bool,
    show_warnings: bool,
    created_at: Option<String>,
}

fn value_text(value: &CellValue) -> String {
    match value {
        CellValue::Empty => "empty".to_string(),
        CellValue::Number(n) => format!("number {:016x} ({})", n.to_bits(), n),
        CellValue::Text(t) => format!("text {t}"),
        CellValue::Error(e) => format!("error {e}"),
    }
}

fn picture_of(workbook: &Workbook) -> Picture {
    let sheets = (0..workbook.sheet_count())
        .map(|i| {
            let sheet = workbook.get_sheet(i).unwrap();
            let mut addresses = sheet.cell_addresses();
            addresses.sort_by_key(|a| a.to_string());
            let cells = addresses
                .into_iter()
                .map(|addr| {
                    let cell = sheet.get(&addr).unwrap();
                    // A formula cell in error keeps the unit of its last
                    // good value after an edit, but not after a load (or an
                    // undo, which rebuilds like a load); the unit of an
                    // error is not shown or used, so it is left out.
                    let unit = |unit: &str| match cell.value() {
                        CellValue::Error(_) => "(error)".to_string(),
                        _ => unit.to_string(),
                    };
                    CellPicture {
                        address: addr.to_string(),
                        value: value_text(cell.value()),
                        storage_unit: unit(cell.storage_unit().canonical()),
                        display_unit: unit(cell.display_unit().canonical()),
                        formula: cell.formula().map(str::to_string),
                        warning: cell.warning().map(str::to_string),
                        error_code: cell.error_code().map(str::to_string),
                    }
                })
                .collect();
            let mut column_widths: Vec<_> = sheet
                .get_all_column_widths()
                .iter()
                .map(|(c, w)| (c.clone(), w.to_bits()))
                .collect();
            column_widths.sort();
            let mut row_heights: Vec<_> = sheet
                .get_all_row_heights()
                .iter()
                .map(|(r, h)| (*r, h.to_bits()))
                .collect();
            row_heights.sort();
            SheetPicture {
                name: sheet.name().to_string(),
                cells,
                column_widths,
                row_heights,
            }
        })
        .collect();
    let mut names: Vec<_> = workbook
        .list_named_ranges()
        .into_iter()
        .map(|(name, sheet, addr)| (name, sheet, addr.to_string()))
        .collect();
    names.sort();
    Picture {
        name: workbook.name().to_string(),
        sheets,
        active_sheet: workbook.active_sheet_index(),
        names,
        display_mode: workbook.display_preference().name().to_string(),
        preferences: workbook.unit_preferences().clone(),
        auto_recalculate: workbook.settings().auto_recalculate,
        show_warnings: workbook.settings().show_warnings,
        created_at: workbook.created_at().map(str::to_string),
    }
}

fn picture(state: &AppState) -> Picture {
    state.with_workbook(|wb| Ok(picture_of(wb))).unwrap()
}

fn history(state: &AppState) -> HistoryState {
    get_history_state_impl(state).unwrap()
}

fn is_dirty(state: &AppState) -> bool {
    state.with_workbook(|wb| Ok(wb.is_dirty())).unwrap()
}

fn revision(state: &AppState) -> u64 {
    state.with_workbook(|wb| Ok(wb.revision())).unwrap()
}

fn set(state: &AppState, address: &str, value: &str) {
    set_cell_impl(state, None, address.to_string(), value.to_string())
        .unwrap_or_else(|e| panic!("setting {address} to {value:?}: {e}"));
}

fn value_at(state: &AppState, sheet: usize, address: &str) -> String {
    let picture = picture(state);
    picture.sheets[sheet]
        .cells
        .iter()
        .find(|c| c.address == address)
        .map(|c| c.value.clone())
        .unwrap_or_else(|| panic!("no cell {address} on sheet {sheet}"))
}

fn number(n: f64) -> String {
    value_text(&CellValue::Number(n))
}

/// A workbook with something of everything: units, formulas, a warning, an
/// error, a name used from another sheet, sizes and preferences. Its own
/// edits stay in the history; tests look at the steps above them.
fn fixture() -> AppState {
    let state = AppState::default();
    create_workbook_impl(&state, "fixture".into()).unwrap();
    set(&state, "A1", "100 m");
    set(&state, "A2", "3 ft");
    set(&state, "A3", "=A1 + A2");
    set(&state, "A4", "=A1 + 10 s"); // a unit warning
    set(&state, "A5", "=1/0"); // an error with a code
    set(&state, "B1", "price: 25 USD");
    set(&state, "B2", "=price * 4");
    set(&state, "C1", "Label");
    set(&state, "C2", "7%");
    set_column_width_impl(&state, None, "B".into(), 140.0).unwrap();
    set_row_height_impl(&state, None, 2, 33.0).unwrap();
    add_sheet_impl(&state).unwrap();
    set_cell_impl(&state, Some(1), "A1".into(), "=price + 5 USD".into()).unwrap();
    set_cell_impl(&state, Some(1), "A2".into(), "2 kg".into()).unwrap();
    set_currency_rate_impl(&state, "EUR".into(), 0.9).unwrap();
    state
}

/// Run `change` and check that undo puts the workbook back exactly and
/// redo brings the change back exactly, with `label` as the step's name.
fn check_round_trip(label: &str, change: impl FnOnce(&AppState)) {
    let state = fixture();
    let before = picture(&state);
    change(&state);
    let after = picture(&state);
    assert_ne!(before, after, "{label}: the change changed nothing");
    assert_eq!(history(&state).undo_label.as_deref(), Some(label));

    let revision_before_undo = revision(&state);
    assert_eq!(undo_impl(&state).unwrap(), label);
    assert_eq!(picture(&state), before, "{label}: undo");
    assert!(revision(&state) > revision_before_undo, "{label}: revision");
    assert!(is_dirty(&state));
    assert_eq!(history(&state).redo_label.as_deref(), Some(label));

    assert_eq!(redo_impl(&state).unwrap(), label);
    assert_eq!(picture(&state), after, "{label}: redo");
    assert_eq!(history(&state).undo_label.as_deref(), Some(label));
    assert!(!history(&state).can_redo);

    // And back once more: the steps are reusable.
    undo_impl(&state).unwrap();
    assert_eq!(picture(&state), before, "{label}: second undo");
}

// ---- every undoable command ----

#[test]
fn cell_edits_undo_and_redo() {
    check_round_trip("Edit A1", |s| set(s, "A1", "250 cm"));
    check_round_trip("Edit A1", |s| {
        set_cell_as_typed_impl(s, None, "A1".into(), "7".into()).unwrap();
    });
    check_round_trip("Edit D7", |s| set(s, "d7", "=A3 * 2"));
    check_round_trip("Clear A1", |s| set(s, "A1", ""));
    check_round_trip("Edit A2", |s| {
        set_cell_impl(s, Some(1), "A2".into(), "5 lb".into()).unwrap();
    });
}

#[test]
fn a_labelled_edit_that_creates_a_name_undoes_the_name_too() {
    check_round_trip("Edit D1", |s| set(s, "D1", "rate: 3 USD/hr"));

    // A formula that already used the name follows it both ways.
    let state = fixture();
    set(&state, "D2", "=rate * 8 hr");
    set(&state, "D1", "rate: 3 USD/hr");
    let has_rate = |state: &AppState| picture(state).names.iter().any(|(n, _, _)| n == "rate");
    assert!(has_rate(&state));
    assert_eq!(value_at(&state, 0, "D2"), number(24.0));
    undo_impl(&state).unwrap();
    assert!(!has_rate(&state));
    assert!(value_at(&state, 0, "D2").starts_with("error"));
    redo_impl(&state).unwrap();
    assert!(has_rate(&state));
    assert_eq!(value_at(&state, 0, "D2"), number(24.0));
}

#[test]
fn row_and_column_edits_undo_and_redo() {
    check_round_trip("Insert row 1", |s| {
        insert_row_before_impl(s, None, 1).unwrap()
    });
    check_round_trip("Insert row 3", |s| {
        insert_row_after_impl(s, None, 2).unwrap()
    });
    check_round_trip("Delete row 1", |s| delete_row_impl(s, None, 1).unwrap());
    check_round_trip("Insert column A", |s| {
        insert_column_before_impl(s, None, "A".into()).unwrap()
    });
    check_round_trip("Insert column C", |s| {
        insert_column_after_impl(s, None, "B".into()).unwrap()
    });
    // Deleting column B deletes the named cell, so the name goes too.
    check_round_trip("Delete column B", |s| {
        delete_column_impl(s, None, "B".into()).unwrap()
    });
}

#[test]
fn sheet_edits_undo_and_redo() {
    check_round_trip("Add sheet", |s| {
        add_sheet_impl(s).unwrap();
    });
    check_round_trip("Rename sheet Sheet1 to Data", |s| {
        rename_sheet_impl(s, 0, "Data".into()).unwrap()
    });
    // The named cell's sheet goes, so formulas on Sheet2 lose the name.
    check_round_trip("Delete sheet Sheet1", |s| delete_sheet_impl(s, 0).unwrap());
    check_round_trip("Delete sheet Sheet2", |s| delete_sheet_impl(s, 1).unwrap());

    // Undo goes back to the sheet that was active when the step was taken.
    let state = fixture();
    set_active_sheet_impl(&state, 1).unwrap();
    delete_sheet_impl(&state, 1).unwrap();
    assert_eq!(picture(&state).active_sheet, 0);
    undo_impl(&state).unwrap();
    assert_eq!(picture(&state).active_sheet, 1);
    assert_eq!(picture(&state).sheets.len(), 2);
}

#[test]
fn name_edits_undo_and_redo() {
    check_round_trip("Create name total", |s| {
        create_named_range_impl(s, "total".into(), 0, "A3".into()).unwrap()
    });
    check_round_trip("Rename name price to cost", |s| {
        rename_named_range_impl(s, "price".into(), "cost".into()).unwrap()
    });
    check_round_trip("Delete name price", |s| {
        delete_named_range_impl(s, "price".into()).unwrap()
    });
}

#[test]
fn size_edits_undo_and_redo() {
    check_round_trip("Resize column B", |s| {
        set_column_width_impl(s, None, "B".into(), 200.0).unwrap()
    });
    check_round_trip("Resize column D", |s| {
        set_column_width_impl(s, None, "D".into(), 80.0).unwrap()
    });
    check_round_trip("Resize row 5", |s| {
        set_row_height_impl(s, None, 5, 40.0).unwrap()
    });
}

#[test]
fn preference_edits_undo_and_redo() {
    check_round_trip("Switch display to Metric", |s| {
        set_display_mode_impl(s, "Metric".into()).unwrap()
    });
    check_round_trip("Use CGS units", |s| {
        set_metric_system_impl(s, "CGS".into()).unwrap()
    });
    check_round_trip("Set GBP rate", |s| {
        set_currency_rate_impl(s, "GBP".into(), 0.75).unwrap()
    });
    check_round_trip("Change unit preferences", |s| {
        let mut preferences = get_unit_preferences_impl(s).unwrap();
        preferences.metric_length = "km".into();
        preferences.time_rate_unit = "month".into();
        update_unit_preferences_impl(s, preferences).unwrap()
    });
}

// ---- recalculation ----

#[test]
fn formulas_are_recalculated_after_undo_and_redo() {
    let state = fixture();
    set(&state, "A1", "200 m");
    set(&state, "B1", "40 USD"); // the named cell `price`
    assert_eq!(value_at(&state, 0, "B2"), number(160.0));
    assert_eq!(value_at(&state, 1, "A1"), number(45.0));

    undo_impl(&state).unwrap();
    assert_eq!(value_at(&state, 0, "B2"), number(100.0));
    assert_eq!(
        value_at(&state, 1, "A1"),
        number(30.0),
        "a dependent on another sheet"
    );
    undo_impl(&state).unwrap();
    assert_eq!(value_at(&state, 0, "A1"), number(100.0));
    assert_eq!(value_at(&state, 0, "A3"), number(100.0 + 0.9144));

    redo_impl(&state).unwrap();
    assert_eq!(value_at(&state, 0, "A3"), number(200.0 + 0.9144));
    redo_impl(&state).unwrap();
    assert_eq!(value_at(&state, 1, "A1"), number(45.0));
}

// ---- what is not recorded ----

/// A command that fails, returning its error kind.
type FailingCommand = dyn Fn(&AppState) -> ErrorKind;

#[test]
fn a_failed_command_adds_no_step_and_keeps_the_redo_steps() {
    let state = fixture();
    set(&state, "D1", "1");
    set(&state, "D2", "2");
    undo_impl(&state).unwrap();
    let expected = history(&state);
    assert_eq!(expected.undo_label.as_deref(), Some("Edit D1"));
    assert_eq!(expected.redo_label.as_deref(), Some("Edit D2"));
    let before = picture(&state);

    let failures: Vec<(&str, Box<FailingCommand>)> = vec![
        (
            "a formula that does not parse",
            Box::new(|s| {
                set_cell_impl(s, None, "E1".into(), "=1 +".into())
                    .unwrap_err()
                    .kind
            }),
        ),
        (
            "a circular formula",
            Box::new(|s| {
                set_cell_impl(s, None, "A1".into(), "=A3".into())
                    .unwrap_err()
                    .kind
            }),
        ),
        (
            "a bad address",
            Box::new(|s| {
                set_cell_impl(s, None, "1A".into(), "5".into())
                    .unwrap_err()
                    .kind
            }),
        ),
        (
            "a label naming another cell",
            Box::new(|s| {
                set_cell_impl(s, None, "E1".into(), "price: 1".into())
                    .unwrap_err()
                    .kind
            }),
        ),
        (
            "a sheet name in use",
            Box::new(|s| rename_sheet_impl(s, 0, "sheet2".into()).unwrap_err().kind),
        ),
        (
            "an existing name",
            Box::new(|s| {
                create_named_range_impl(s, "price".into(), 0, "A1".into())
                    .unwrap_err()
                    .kind
            }),
        ),
        (
            "a missing name",
            Box::new(|s| delete_named_range_impl(s, "nope".into()).unwrap_err().kind),
        ),
        (
            "row 0",
            Box::new(|s| delete_row_impl(s, None, 0).unwrap_err().kind),
        ),
        (
            "a missing sheet",
            Box::new(|s| {
                set_column_width_impl(s, Some(9), "A".into(), 1.0)
                    .unwrap_err()
                    .kind
            }),
        ),
        (
            "a bad display mode",
            Box::new(|s| set_display_mode_impl(s, "Martian".into()).unwrap_err().kind),
        ),
        (
            "a zero currency rate",
            Box::new(|s| {
                set_currency_rate_impl(s, "EUR".into(), 0.0)
                    .unwrap_err()
                    .kind
            }),
        ),
    ];
    for (what, fail) in failures {
        let kind = fail(&state);
        assert_ne!(kind, ErrorKind::Internal, "{what}");
        assert_eq!(history(&state), expected, "{what}");
        assert_eq!(picture(&state), before, "{what}");
    }

    // Deleting the last sheet fails too.
    let single = AppState::default();
    create_workbook_impl(&single, "one".into()).unwrap();
    assert_eq!(
        delete_sheet_impl(&single, 0).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert!(!history(&single).can_undo);
}

#[test]
fn a_command_that_changes_nothing_adds_no_step() {
    let state = fixture();
    let expected = history(&state);
    set_display_mode_impl(&state, "AsEntered".into()).unwrap();
    let preferences = get_unit_preferences_impl(&state).unwrap();
    update_unit_preferences_impl(&state, preferences).unwrap();
    rename_named_range_impl(&state, "price".into(), "price".into()).unwrap();
    assert_eq!(history(&state), expected);
}

#[test]
fn switching_sheets_is_not_undoable() {
    let state = fixture();
    let expected = history(&state);
    set_active_sheet_impl(&state, 1).unwrap();
    set_active_sheet_impl(&state, 0).unwrap();
    assert_eq!(history(&state), expected);
}

#[test]
fn undo_past_the_start_and_redo_past_the_end_are_typed_errors() {
    let state = AppState::default();
    assert_eq!(undo_impl(&state).unwrap_err().kind, ErrorKind::NoWorkbook);
    assert_eq!(
        get_history_state_impl(&state).unwrap_err().kind,
        ErrorKind::NoWorkbook
    );
    create_workbook_impl(&state, "t".into()).unwrap();
    assert_eq!(
        history(&state),
        HistoryState {
            can_undo: false,
            can_redo: false,
            undo_label: None,
            redo_label: None,
        }
    );

    let error = undo_impl(&state).unwrap_err();
    assert_eq!(error.kind, ErrorKind::InvalidInput);
    assert_eq!(error.message, "Nothing to undo");
    let error = redo_impl(&state).unwrap_err();
    assert_eq!(error.kind, ErrorKind::InvalidInput);
    assert_eq!(error.message, "Nothing to redo");
    assert_eq!(
        serde_json::to_string(&error).unwrap(),
        r#"{"kind":"invalid_input","message":"Nothing to redo"}"#
    );

    set(&state, "A1", "1");
    undo_impl(&state).unwrap();
    assert_eq!(undo_impl(&state).unwrap_err().message, "Nothing to undo");
    redo_impl(&state).unwrap();
    assert_eq!(redo_impl(&state).unwrap_err().message, "Nothing to redo");
    assert_eq!(value_at(&state, 0, "A1"), number(1.0));
}

#[test]
fn the_history_state_names_the_next_steps() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set(&state, "b3", "5 m");
    insert_row_before_impl(&state, None, 4).unwrap();
    assert_eq!(
        history(&state),
        HistoryState {
            can_undo: true,
            can_redo: false,
            undo_label: Some("Insert row 4".into()),
            redo_label: None,
        }
    );
    undo_impl(&state).unwrap();
    assert_eq!(
        history(&state),
        HistoryState {
            can_undo: true,
            can_redo: true,
            undo_label: Some("Edit B3".into()),
            redo_label: Some("Insert row 4".into()),
        }
    );
    let json = serde_json::to_value(history(&state)).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "can_undo": true,
            "can_redo": true,
            "undo_label": "Edit B3",
            "redo_label": "Insert row 4",
        })
    );
    // A new change drops the redo step.
    set(&state, "C1", "x");
    assert!(!history(&state).can_redo);
}

// ---- files ----

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unicel_undo_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn new_and_load_clear_the_history() {
    let state = fixture();
    assert!(history(&state).can_undo);
    create_workbook_impl(&state, "new".into()).unwrap();
    assert!(!history(&state).can_undo);

    let dir = temp_dir("load");
    let path = dir.join("book.usheet").to_string_lossy().to_string();
    set(&state, "A1", "1");
    save_workbook_impl(&state, path.clone()).unwrap();
    set(&state, "A1", "2");
    undo_impl(&state).unwrap();
    assert!(history(&state).can_undo && history(&state).can_redo);

    load_workbook_impl(&state, path).unwrap();
    let after_load = history(&state);
    assert!(!after_load.can_undo && !after_load.can_redo);
    assert_eq!(undo_impl(&state).unwrap_err().message, "Nothing to undo");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn saving_keeps_the_history_and_undo_after_a_save_is_unsaved() {
    let dir = temp_dir("save");
    let path = dir.join("book.usheet").to_string_lossy().to_string();
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set(&state, "A1", "1 m");
    set(&state, "A2", "=A1 * 3");
    save_workbook_impl(&state, path.clone()).unwrap();
    assert!(!is_dirty(&state));
    assert_eq!(history(&state).undo_label.as_deref(), Some("Edit A2"));

    undo_impl(&state).unwrap();
    assert!(is_dirty(&state), "the workbook now differs from the file");
    save_workbook_impl(&state, path.clone()).unwrap();
    assert!(!is_dirty(&state));
    redo_impl(&state).unwrap();
    assert!(is_dirty(&state), "redo after a save is unsaved too");
    assert_eq!(value_at(&state, 0, "A2"), number(3.0));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn undo_restores_a_loaded_example_exactly() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let state = AppState::default();
    let path = dir.join("construction_estimator.usheet");
    load_workbook_impl(&state, path.to_string_lossy().to_string()).unwrap();
    let loaded = picture(&state);
    set(&state, "A1", "changed");
    insert_row_before_impl(&state, None, 2).unwrap();
    undo_impl(&state).unwrap();
    undo_impl(&state).unwrap();
    assert_eq!(picture(&state), loaded);
}

// ---- capacity ----

#[test]
fn only_the_last_100_steps_are_kept() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    for i in 1..=150 {
        set(&state, "A1", &i.to_string());
    }
    for _ in 0..100 {
        undo_impl(&state).unwrap();
    }
    assert_eq!(undo_impl(&state).unwrap_err().message, "Nothing to undo");
    assert_eq!(value_at(&state, 0, "A1"), number(50.0));
    for _ in 0..100 {
        redo_impl(&state).unwrap();
    }
    assert_eq!(value_at(&state, 0, "A1"), number(150.0));
}

// ---- random runs ----

#[derive(Debug, Clone)]
enum Op {
    Set(usize, usize, usize),
    InsertRow(usize),
    DeleteRow(usize),
    InsertColumn(usize),
    DeleteColumn(usize),
    AddSheet,
    Name(usize, usize, usize),
    Width(usize, u16),
    Display(usize),
}

const CONTENTS: &[&str] = &[
    "5 m",
    "12 ft",
    "3",
    "40 USD",
    "Text",
    "",
    "=A1 + B1",
    "=A1 * 2",
    "=SUM(A1:A4)",
    "=B2 / 2 s",
    "=A1 + 3 s",
    "=x * 2",
    "=C1",
    "x: 7 kg",
    "=1/0",
];
const COLUMNS: &[&str] = &["A", "B", "C", "D"];
const NAMES: &[&str] = &["x", "y"];
const MODES: &[&str] = &["AsEntered", "Metric", "Imperial"];

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (0..4usize, 1..5usize, 0..CONTENTS.len()).prop_map(|(c, r, v)| Op::Set(c, r, v)),
        1 => (1..5usize).prop_map(Op::InsertRow),
        1 => (1..5usize).prop_map(Op::DeleteRow),
        1 => (0..4usize).prop_map(Op::InsertColumn),
        1 => (0..4usize).prop_map(Op::DeleteColumn),
        1 => Just(Op::AddSheet),
        1 => (0..NAMES.len(), 0..4usize, 1..5usize).prop_map(|(n, c, r)| Op::Name(n, c, r)),
        1 => (0..4usize, 40..300u16).prop_map(|(c, w)| Op::Width(c, w)),
        1 => (0..MODES.len()).prop_map(Op::Display),
    ]
}

/// Apply one operation; failures (a circular formula, a name in use) are
/// expected and add no step.
fn apply(state: &AppState, op: &Op) {
    let _ = match op {
        Op::Set(c, r, v) => set_cell_impl(
            state,
            None,
            format!("{}{}", COLUMNS[*c], r),
            CONTENTS[*v].to_string(),
        )
        .map(|_| ()),
        Op::InsertRow(r) => insert_row_before_impl(state, None, *r),
        Op::DeleteRow(r) => delete_row_impl(state, None, *r),
        Op::InsertColumn(c) => insert_column_after_impl(state, None, COLUMNS[*c].into()),
        Op::DeleteColumn(c) => delete_column_impl(state, None, COLUMNS[*c].into()),
        Op::AddSheet => add_sheet_impl(state).map(|_| ()),
        Op::Name(n, c, r) => {
            create_named_range_impl(state, NAMES[*n].into(), 0, format!("{}{}", COLUMNS[*c], r))
        }
        Op::Width(c, w) => set_column_width_impl(state, None, COLUMNS[*c].into(), f64::from(*w)),
        Op::Display(m) => set_display_mode_impl(state, MODES[*m].into()),
    };
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Undoing every step of a random run returns to the start, and redoing
    /// every step returns to the end.
    #[test]
    fn undoing_a_run_returns_to_the_start_and_redoing_it_to_the_end(
        ops in prop::collection::vec(op(), 1..25)
    ) {
        let state = AppState::default();
        create_workbook_impl(&state, "run".into()).unwrap();
        set(&state, "A1", "1 m");
        set(&state, "B2", "=A1 * 4");
        let start = picture(&state);

        // A step is recorded exactly when an operation changes the workbook.
        let mut steps = 0;
        for op in &ops {
            let before = revision(&state);
            apply(&state, op);
            if revision(&state) != before {
                steps += 1;
            }
        }
        let end = picture(&state);

        for _ in 0..steps {
            undo_impl(&state).unwrap();
        }
        prop_assert_eq!(picture(&state), start);

        prop_assert_eq!(history(&state).undo_label, Some("Edit B2".to_string()));
        for _ in 0..steps {
            redo_impl(&state).unwrap();
        }
        prop_assert!(!history(&state).can_redo);
        prop_assert_eq!(picture(&state), end);
    }
}
