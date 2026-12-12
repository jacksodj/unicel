//! Display mode and unit preferences belong to the workbook: the commands
//! change the workbook (marking it unsaved), `.usheet` files keep them, and
//! the display currency rates change what is shown, never formula results.

use std::path::PathBuf;
use unicel_lib::commands::workbook::{
    create_workbook_impl, get_currencies_impl, get_display_mode_impl, get_load_warnings_impl,
    get_sheet_cells_impl, get_unit_preferences_impl, get_workbook_info_impl, load_workbook_impl,
    save_workbook_impl, set_cell_impl, set_currency_rate_impl, set_display_mode_impl,
    set_metric_system_impl, update_unit_preferences_impl, AppState, CellData, CellValueData,
};
use unicel_lib::commands::ErrorKind;
use unicel_lib::core::settings::{MetricSystem, UnitPreferences};
use unicel_lib::core::workbook::DisplayPreference;
use unicel_lib::formats::json::WorkbookFile;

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
    create_workbook_impl(&state, "t".into()).unwrap();
    state
}

fn cell(state: &AppState, a1: &str) -> CellData {
    get_sheet_cells_impl(state, None)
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
    get_workbook_info_impl(state).unwrap().is_dirty
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

#[test]
fn display_mode_strings_are_the_ones_the_frontend_sends() {
    let state = with_workbook();
    assert_eq!(get_display_mode_impl(&state).unwrap(), "AsEntered");
    for mode in ["Metric", "Imperial", "AsEntered"] {
        set_display_mode_impl(&state, mode.into()).unwrap();
        assert_eq!(get_display_mode_impl(&state).unwrap(), mode);
    }
    for bad in ["metric", "As Entered", ""] {
        let error = set_display_mode_impl(&state, bad.into()).unwrap_err();
        assert_eq!(error.kind, ErrorKind::InvalidInput);
    }
}

#[test]
fn preferences_need_a_workbook() {
    let state = AppState::default();
    assert_eq!(
        set_display_mode_impl(&state, "Metric".into())
            .unwrap_err()
            .kind,
        ErrorKind::NoWorkbook
    );
    assert_eq!(
        get_unit_preferences_impl(&state).unwrap_err().kind,
        ErrorKind::NoWorkbook
    );
}

#[test]
fn changing_preferences_marks_the_workbook_unsaved() {
    let dir = temp_dir("dirty");
    let path = path_string(&dir.join("t.usheet"));
    let state = with_workbook();
    let save = |state: &AppState| {
        save_workbook_impl(state, path.clone()).unwrap();
        assert!(!is_dirty(state));
    };

    save(&state);
    set_display_mode_impl(&state, "Metric".into()).unwrap();
    assert!(is_dirty(&state));

    save(&state);
    set_display_mode_impl(&state, "Metric".into()).unwrap();
    assert!(!is_dirty(&state), "the same mode again is not a change");

    set_metric_system_impl(&state, "CGS".into()).unwrap();
    assert!(is_dirty(&state));
    let prefs = get_unit_preferences_impl(&state).unwrap();
    assert_eq!(prefs.metric_system, MetricSystem::CGS);
    assert_eq!(
        (prefs.metric_length.as_str(), prefs.metric_mass.as_str()),
        ("cm", "g")
    );
    assert_eq!(
        set_metric_system_impl(&state, "SI".into())
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );

    save(&state);
    set_currency_rate_impl(&state, "CHF".into(), 0.9).unwrap();
    assert!(is_dirty(&state));
    assert!(get_currencies_impl(&state)
        .unwrap()
        .contains(&"CHF".to_string()));

    save(&state);
    let mut prefs = get_unit_preferences_impl(&state).unwrap();
    prefs.time_rate_unit = "month".into();
    update_unit_preferences_impl(&state, prefs).unwrap();
    assert!(is_dirty(&state));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preferences_are_saved_in_the_file() {
    let dir = temp_dir("saved");
    let path = path_string(&dir.join("prefs.usheet"));
    let state = with_workbook();
    set_cell_impl(&state, None, "A1".into(), "1609.344 m".into()).unwrap();
    set_display_mode_impl(&state, "Imperial".into()).unwrap();
    set_metric_system_impl(&state, "CGS".into()).unwrap();
    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    let mut prefs = get_unit_preferences_impl(&state).unwrap();
    prefs.imperial_length = "mi".into();
    prefs.time_rate_unit = "day".into();
    update_unit_preferences_impl(&state, prefs.clone()).unwrap();
    save_workbook_impl(&state, path.clone()).unwrap();

    let json = std::fs::read_to_string(&path).unwrap();
    assert!(
        json.contains(r#""display_preference": "Imperial""#),
        "{json}"
    );
    assert!(json.contains(r#""unit_preferences""#), "{json}");

    // A new session starts from defaults, then the file brings them back.
    let loaded = AppState::default();
    create_workbook_impl(&loaded, "other".into()).unwrap();
    assert_eq!(get_display_mode_impl(&loaded).unwrap(), "AsEntered");
    load_workbook_impl(&loaded, path).unwrap();
    assert!(get_load_warnings_impl(&loaded).unwrap().is_empty());
    assert!(!is_dirty(&loaded));
    assert_eq!(get_display_mode_impl(&loaded).unwrap(), "Imperial");
    assert_eq!(get_unit_preferences_impl(&loaded).unwrap(), prefs);
    assert_eq!(
        get_unit_preferences_impl(&loaded)
            .unwrap()
            .currency_rate("EUR"),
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
fn a_user_currency_rate_changes_the_display_but_not_formulas() {
    let state = with_workbook();
    set_cell_impl(&state, None, "A1".into(), "100 EUR".into()).unwrap();
    set_cell_impl(&state, None, "B1".into(), "=A1 + 5USD".into()).unwrap();

    // Stored values: formulas use the unit library's fixed rate (1 EUR = 1.08 USD).
    let formula_value = 100.0 + 5.0 / 1.08;
    let stored = cell(&state, "B1");
    assert_eq!(stored.storage_unit, "EUR");
    assert!(close(number(&stored), formula_value), "{stored:?}");

    // Metric mode shows currencies in the preferred currency (USD); out of
    // the box at the library's rate.
    set_display_mode_impl(&state, "Metric".into()).unwrap();
    let shown = cell(&state, "A1");
    assert_eq!(shown.display_unit.as_deref(), Some("USD"));
    assert!(close(number(&shown), 108.0), "{shown:?}");

    // With a user rate of 0.5 EUR per USD, 100 EUR shows as 200 USD.
    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    let shown = cell(&state, "A1");
    assert!(close(number(&shown), 200.0), "{shown:?}");
    let shown = cell(&state, "B1");
    assert!(close(number(&shown), formula_value / 0.5), "{shown:?}");

    // The formula's stored result is unchanged, also after recalculation.
    set_cell_impl(&state, None, "B1".into(), "=A1 + 5USD".into()).unwrap();
    set_display_mode_impl(&state, "AsEntered".into()).unwrap();
    let stored = cell(&state, "B1");
    assert_eq!(stored.storage_unit, "EUR");
    assert!(close(number(&stored), formula_value), "{stored:?}");
}
