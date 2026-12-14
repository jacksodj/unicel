//! Display mode and unit preferences belong to the workbook: the commands
//! change the workbook (marking it unsaved), `.usheet` files keep them, and
//! the currency rates change what is shown and what formulas compute alike.

use std::path::PathBuf;
use unicel_app::ErrorKind;
use unicel_app::{AppState, CellData, CellValueData};
use unicel_core::formats::json::WorkbookFile;
use unicel_core::settings::{MetricSystem, UnitPreferences};
use unicel_core::workbook::DisplayPreference;

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("unicel_preferences_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn path_string(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

fn with_workbook() -> AppState {
    let state = AppState::default();
    state.create_workbook("t".into()).unwrap();
    state
}

fn cell(state: &AppState, a1: &str) -> CellData {
    state
        .get_sheet_cells(None)
        .unwrap()
        .into_iter()
        .find(|(a, _)| a == a1)
        .map(|(_, data)| data)
        .unwrap_or_else(|| panic!("no cell {a1}"))
}

fn number(data: &CellData) -> f64 {
    match data.value {
        CellValueData::Number { value } => value,
        ref other => panic!("not a number: {other:?}"),
    }
}

fn is_dirty(state: &AppState) -> bool {
    state.get_workbook_info().unwrap().is_dirty
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

#[test]
fn display_mode_strings_are_the_ones_the_frontend_sends() {
    let state = with_workbook();
    assert_eq!(state.get_display_mode().unwrap(), "AsEntered");
    for mode in ["Metric", "Imperial", "AsEntered"] {
        state.set_display_mode(mode.into()).unwrap();
        assert_eq!(state.get_display_mode().unwrap(), mode);
    }
    for bad in ["metric", "As Entered", ""] {
        let error = state.set_display_mode(bad.into()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidInput);
    }
}

#[test]
fn preferences_need_a_workbook() {
    let state = AppState::default();
    assert_eq!(
        state.set_display_mode("Metric".into()).unwrap_err().kind,
        ErrorKind::NoWorkbook
    );
    assert_eq!(
        state.get_unit_preferences().unwrap_err().kind,
        ErrorKind::NoWorkbook
    );
}

#[test]
fn changing_preferences_marks_the_workbook_unsaved() {
    let dir = temp_dir("dirty");
    let path = path_string(&dir.join("t.usheet"));
    let state = with_workbook();
    let save = |state: &AppState| {
        state.save_workbook(path.clone()).unwrap();
        assert!(!is_dirty(state));
    };

    save(&state);
    state.set_display_mode("Metric".into()).unwrap();
    assert!(is_dirty(&state));

    save(&state);
    state.set_display_mode("Metric".into()).unwrap();
    assert!(!is_dirty(&state), "the same mode again is not a change");

    state.set_metric_system("CGS".into()).unwrap();
    assert!(is_dirty(&state));
    let prefs = state.get_unit_preferences().unwrap();
    assert_eq!(prefs.metric_system, MetricSystem::CGS);
    assert_eq!(
        (prefs.metric_length.as_str(), prefs.metric_mass.as_str()),
        ("cm", "g")
    );
    assert_eq!(
        state.set_metric_system("SI".into()).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    save(&state);
    state.set_currency_rate("CHF".into(), 0.9).unwrap();
    assert!(is_dirty(&state));
    assert!(state.get_currencies().unwrap().contains(&"CHF".to_string()));

    save(&state);
    let mut prefs = state.get_unit_preferences().unwrap();
    prefs.time_rate_unit = "month".into();
    state.update_unit_preferences(prefs).unwrap();
    assert!(is_dirty(&state));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preferences_are_saved_in_the_file() {
    let dir = temp_dir("saved");
    let path = path_string(&dir.join("prefs.usheet"));
    let state = with_workbook();
    state
        .set_cell(None, "A1".into(), "1609.344 m".into(), None)
        .unwrap();
    state.set_display_mode("Imperial".into()).unwrap();
    state.set_metric_system("CGS".into()).unwrap();
    state.set_currency_rate("EUR".into(), 0.5).unwrap();
    let mut prefs = state.get_unit_preferences().unwrap();
    prefs.imperial_length = "mi".into();
    prefs.time_rate_unit = "day".into();
    state.update_unit_preferences(prefs.clone()).unwrap();
    state.save_workbook(path.clone()).unwrap();

    let json = std::fs::read_to_string(&path).unwrap();
    assert!(
        json.contains(r#""display_preference": "Imperial""#),
        "{json}"
    );
    assert!(json.contains(r#""unit_preferences""#), "{json}");

    // A new session starts from defaults, then the file brings them back.
    let loaded = AppState::default();
    loaded.create_workbook("other".into()).unwrap();
    assert_eq!(loaded.get_display_mode().unwrap(), "AsEntered");
    loaded.load_workbook(path).unwrap();
    assert!(loaded.get_load_warnings().unwrap().is_empty());
    assert!(!is_dirty(&loaded));
    assert_eq!(loaded.get_display_mode().unwrap(), "Imperial");
    assert_eq!(loaded.get_unit_preferences().unwrap(), prefs);
    assert_eq!(
        loaded.get_unit_preferences().unwrap().currency_rate("EUR"),
        Some(0.5)
    );
    // ...and the display follows them: metres shown in the imperial length.
    let shown = cell(&loaded, "A1");
    assert_eq!(shown.display_unit.as_deref(), Some("mi"));
    assert!((number(&shown) - 1.0).abs() < 1e-5, "{shown:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_without_preferences_loads_the_defaults() {
    let json = r#"{
        "version": "1.0",
        "metadata": {"created_at": "2024-01-02T03:04:05+00:00", "modified_at": "2024-01-02T03:04:05+00:00", "app_version": "0.1.0"},
        "workbook": {
            "name": "t",
            "settings": {"display_preference": "Metric", "auto_recalculate": true, "show_warnings": true},
            "sheets": [{"name": "Sheet1", "cells": {}}],
            "active_sheet": 0
        }
    }"#;
    let (workbook, warnings) = WorkbookFile::from_json(json)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert!(warnings.is_empty(), "{warnings:#?}");
    assert!(!workbook.is_dirty());
    assert_eq!(workbook.display_preference(), DisplayPreference::Metric);
    assert_eq!(workbook.unit_preferences(), &UnitPreferences::default());
}

#[test]
fn a_file_with_a_bad_rate_loads_with_a_warning() {
    let json = r#"{
        "version": "1.0",
        "metadata": {"created_at": "", "modified_at": "", "app_version": "0.1.0"},
        "workbook": {
            "name": "t",
            "settings": {"display_preference": "AsEntered", "auto_recalculate": true, "show_warnings": true,
                         "unit_preferences": {"currency": "EUR", "currency_rates": {"EUR": -1.0}}},
            "sheets": [{"name": "Sheet1", "cells": {}}],
            "active_sheet": 0
        }
    }"#;
    let (workbook, warnings) = WorkbookFile::from_json(json)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:#?}");
    assert!(
        warnings[0].message.contains("unit preferences"),
        "{warnings:#?}"
    );
    assert_eq!(workbook.unit_preferences(), &UnitPreferences::default());
}

#[test]
fn a_user_currency_rate_changes_the_display_and_formulas_alike() {
    let state = with_workbook();
    state
        .set_cell(None, "A1".into(), "100 EUR".into(), None)
        .unwrap();
    state
        .set_cell(None, "B1".into(), "=A1 + 5USD".into(), None)
        .unwrap();

    // Out of the box the workbook's EUR rate is the library's (1 EUR = 1.08 USD).
    let stored = cell(&state, "B1");
    assert_eq!(stored.storage_unit, "EUR");
    assert!(close(number(&stored), 100.0 + 5.0 / 1.08), "{stored:?}");

    // Metric mode shows currencies in the preferred currency (USD).
    state.set_display_mode("Metric".into()).unwrap();
    let shown = cell(&state, "A1");
    assert_eq!(shown.display_unit.as_deref(), Some("USD"));
    assert!(close(number(&shown), 108.0), "{shown:?}");

    // With a user rate of 0.5 EUR per USD, 100 EUR shows as 200 USD, and
    // the formula is recalculated at the same rate: 100 EUR + 5 USD is
    // 102.5 EUR, shown as 205 USD.
    state.set_currency_rate("EUR".into(), 0.5).unwrap();
    let shown = cell(&state, "A1");
    assert!(close(number(&shown), 200.0), "{shown:?}");
    let shown = cell(&state, "B1");
    assert!(close(number(&shown), 205.0), "{shown:?}");

    state.set_display_mode("AsEntered".into()).unwrap();
    let stored = cell(&state, "B1");
    assert_eq!(stored.storage_unit, "EUR");
    assert!(close(number(&stored), 102.5), "{stored:?}");
}
