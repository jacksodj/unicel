//! Loading and saving `.usheet` files: nothing is dropped silently, saving
//! is atomic, versions are checked by major number, names work after a
//! load, and the example workbooks round-trip unchanged.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use unicel_lib::commands::workbook::{
    add_sheet_impl, create_named_range_impl, create_workbook_impl, delete_row_impl,
    get_load_warnings_impl, get_sheet_cells_impl, get_workbook_info_impl, load_workbook_impl,
    rename_sheet_impl, save_workbook_impl, set_cell_impl, set_column_width_impl, AppState,
    CellValueData,
};
use unicel_lib::core::cell::CellValue;
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::workbook::Workbook;
use unicel_lib::formats::json::{check_format_version, LoadWarning, WorkbookFile};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "unicel_file_roundtrip_{}_{}",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn number(state: &AppState, a1: &str) -> Option<f64> {
    get_sheet_cells_impl(state, None)
        .unwrap()
        .into_iter()
        .find(|(a, _)| a == a1)
        .and_then(|(_, data)| match data.value {
            CellValueData::Number { value } => Some(value),
            _ => None,
        })
}

fn file_json(version: &str, sheets: &str, named_ranges: &str) -> String {
    format!(
        r#"{{
        "version": "{version}",
        "metadata": {{"created_at": "2024-01-02T03:04:05+00:00", "modified_at": "2024-01-02T03:04:05+00:00", "app_version": "0.1.0"}},
        "workbook": {{
            "name": "t",
            "settings": {{"display_preference": "AsEntered", "auto_recalculate": true, "show_warnings": true}},
            "sheets": [{sheets}],
            "active_sheet": 0,
            "named_ranges": {{{named_ranges}}}
        }}
    }}"#
    )
}

fn number_cell(value: f64, formula: Option<&str>) -> String {
    let formula = formula.map_or("null".to_string(), |f| format!("\"{f}\""));
    format!(
        r#"{{"value": {{"type": "Number", "value": {value}}}, "storage_unit": "", "display_unit": null, "formula": {formula}, "warning": null}}"#
    )
}

// ---------------------------------------------------------------------------
// Names after a load (defect 3)
// ---------------------------------------------------------------------------

#[test]
fn after_loading_a_file_formulas_using_a_name_follow_the_named_cell() {
    let dir = temp_dir("names_after_load");
    let path = dir.join("names.usheet");

    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "5".into()).unwrap();
    create_named_range_impl(&state, "x".into(), 0, "A1".into()).unwrap();
    set_cell_impl(&state, None, "B1".into(), "=x * 2".into()).unwrap();
    assert_eq!(number(&state, "B1"), Some(10.0));
    save_workbook_impl(&state, path_string(&path)).unwrap();

    let loaded = AppState::default();
    load_workbook_impl(&loaded, path_string(&path)).unwrap();
    assert!(get_load_warnings_impl(&loaded).unwrap().is_empty());
    set_cell_impl(&loaded, None, "A1".into(), "7".into()).unwrap();
    assert_eq!(number(&loaded, "B1"), Some(14.0));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn after_loading_a_name_on_one_sheet_drives_formulas_on_another() {
    let mut wb = Workbook::new("t");
    wb.add_sheet();
    wb.set_cell(
        0,
        CellAddr::parse("A1").unwrap(),
        unicel_lib::core::cell::Cell::new(2.0, unicel_lib::core::units::Unit::dimensionless()),
    )
    .unwrap();
    wb.create_named_range("rate", 0, CellAddr::parse("A1").unwrap())
        .unwrap();
    wb.set_cell(
        1,
        CellAddr::parse("A1").unwrap(),
        unicel_lib::core::cell::Cell::with_formula("=rate * 100"),
    )
    .unwrap();
    let json = WorkbookFile::from_workbook(&wb).to_json().unwrap();

    let (mut loaded, warnings) = WorkbookFile::from_json(&json)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    loaded
        .set_cell(
            0,
            CellAddr::parse("A1").unwrap(),
            unicel_lib::core::cell::Cell::new(3.0, unicel_lib::core::units::Unit::dimensionless()),
        )
        .unwrap();
    let total = loaded
        .get_sheet(1)
        .unwrap()
        .get(&CellAddr::parse("A1").unwrap())
        .unwrap()
        .as_number();
    assert_eq!(total, Some(300.0));
}

// ---------------------------------------------------------------------------
// References to other sheets
// ---------------------------------------------------------------------------

/// Formulas are stored as text, so references to other sheets need no new
/// format: a file with formulas that read later sheets (and earlier ones,
/// through ranges and quoted names) loads to the same values, keeps
/// recalculating across sheets, and saves to the same file.
#[test]
fn formulas_that_read_other_sheets_round_trip_whatever_the_sheet_order() {
    let dir = temp_dir("cross_sheet");
    let path = dir.join("cross.usheet");

    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    add_sheet_impl(&state).unwrap();
    add_sheet_impl(&state).unwrap();
    rename_sheet_impl(&state, 2, "Last Sheet".into()).unwrap();
    let set = |sheet: usize, a1: &str, text: &str| {
        set_cell_impl(&state, Some(sheet), a1.into(), text.into()).unwrap();
    };
    // Sheet1 reads sheets that come after it; the last reads the first.
    set(0, "A1", "=SUM(Sheet2!A1:A3) + 'Last Sheet'!B1");
    set(0, "A2", "='last sheet'!B2 * 2");
    set(1, "A1", "1 m");
    set(1, "A2", "50 cm");
    set(1, "A3", "=Sheet1!B1 * 1 m");
    set(0, "B1", "4");
    set(2, "B1", "10 cm");
    set(2, "B2", "=Sheet1!B1 + Sheet2!A1");
    let before = state.with_workbook(|wb| Ok(snapshot(wb))).unwrap();
    assert_eq!(number(&state, "A1"), Some(5.6));
    save_workbook_impl(&state, path_string(&path)).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("=SUM(Sheet2!A1:A3) + 'Last Sheet'!B1"));

    let loaded = AppState::default();
    load_workbook_impl(&loaded, path_string(&path)).unwrap();
    assert!(get_load_warnings_impl(&loaded).unwrap().is_empty());
    let after = loaded.with_workbook(|wb| Ok(snapshot(wb))).unwrap();
    assert_eq!(after, before);

    // Still connected across sheets after the load.
    set_cell_impl(&loaded, Some(1), "A1".into(), "2 m".into()).unwrap();
    assert_eq!(number(&loaded, "A1"), Some(6.6));
    assert_eq!(number(&loaded, "A2"), Some(12.0));

    // Saving the loaded workbook again writes the same sheets.
    let again = dir.join("again.usheet");
    set_cell_impl(&loaded, Some(1), "A1".into(), "1 m".into()).unwrap();
    save_workbook_impl(&loaded, path_string(&again)).unwrap();
    let sheets = |path: &Path| {
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        json["workbook"]["sheets"].clone()
    };
    assert_eq!(sheets(&again), sheets(&path));

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// Nothing dropped silently (defect 4)
// ---------------------------------------------------------------------------

fn damaged_file() -> String {
    let sheet_a = format!(
        r#"{{"name": "Data", "cells": {{
            "A1": {},
            "B1": {},
            "C1": {},
            "?!": {}
        }}}}"#,
        number_cell(1.0, None),
        number_cell(2.0, Some("=B1 + 1")),
        number_cell(0.0, Some("=SUM(")),
        number_cell(4.0, None),
    );
    let sheet_b = r#"{"name": "data", "cells": {}}"#;
    file_json(
        "1.0",
        &format!("{sheet_a}, {sheet_b}"),
        r#""good": {"sheet_index": 0, "cell_address": "A1"},
            "lost_sheet": {"sheet_index": 7, "cell_address": "A1"},
            "bad_cell": {"sheet_index": 0, "cell_address": "??"},
            "Bad Name": {"sheet_index": 0, "cell_address": "A1"}"#,
    )
}

fn has_warning(warnings: &[LoadWarning], cell: Option<&str>, needle: &str) -> bool {
    warnings
        .iter()
        .any(|w| w.cell.as_deref() == cell && w.message.contains(needle))
}

#[test]
fn loading_reports_everything_it_could_not_read_and_keeps_bad_formulas() {
    let file = WorkbookFile::from_json(&damaged_file()).unwrap();
    let (wb, warnings) = file.to_workbook_with_warnings().unwrap();
    let text: Vec<String> = warnings.iter().map(ToString::to_string).collect();

    // The bad address is skipped, with a warning.
    assert!(
        has_warning(&warnings, Some("?!"), "Not a valid cell address"),
        "{text:#?}"
    );

    // The circular formula is kept, as its formula text, with an error.
    let sheet = wb.get_sheet(0).unwrap();
    let circular = sheet.get(&CellAddr::parse("B1").unwrap()).unwrap();
    assert_eq!(circular.formula(), Some("=B1 + 1"));
    assert!(circular.is_error());
    assert!(has_warning(&warnings, Some("B1"), "circular"), "{text:#?}");

    // So is the formula that does not parse.
    let broken = sheet.get(&CellAddr::parse("C1").unwrap()).unwrap();
    assert_eq!(broken.formula(), Some("=SUM("));
    assert!(matches!(broken.value(), CellValue::Error(_)));
    assert!(
        has_warning(&warnings, Some("C1"), "could not be read"),
        "{text:#?}"
    );

    // Names: the good one is restored, each bad one reported.
    assert_eq!(
        wb.get_named_range("good").map(|(s, a)| (s, a.to_string())),
        Some((0, "A1".to_string()))
    );
    for name in ["lost_sheet", "bad_cell", "Bad Name"] {
        assert!(wb.get_named_range(name).is_none());
        assert!(
            has_warning(&warnings, None, &format!("\"{name}\"")),
            "{name}: {text:#?}"
        );
    }

    // A duplicate sheet name (ignoring case) is renamed, with a warning.
    assert_eq!(wb.sheet_names(), vec!["Data", "data (2)"]);
    assert!(warnings
        .iter()
        .any(|w| w.sheet.as_deref() == Some("data") && w.message.contains("renamed")));

    // The plain value cell is intact and the workbook loads clean.
    assert_eq!(
        sheet
            .get(&CellAddr::parse("A1").unwrap())
            .unwrap()
            .as_number(),
        Some(1.0)
    );
    assert!(!wb.is_dirty());

    // The old signature still works, without the warnings.
    assert!(file.to_workbook().is_ok());
}

#[test]
fn load_workbook_keeps_the_warnings_for_the_frontend() {
    let dir = temp_dir("warnings_state");
    let path = dir.join("damaged.usheet");
    std::fs::write(&path, damaged_file()).unwrap();

    let state = AppState::default();
    load_workbook_impl(&state, path_string(&path)).unwrap();
    let warnings = get_load_warnings_impl(&state).unwrap();
    assert!(warnings.len() >= 6, "{warnings:#?}");

    // A new workbook clears them.
    create_workbook_impl(&state, "fresh".into()).unwrap();
    assert!(get_load_warnings_impl(&state).unwrap().is_empty());

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// Atomic save (defect 5)
// ---------------------------------------------------------------------------

fn leftover_temp_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect()
}

#[test]
fn saving_replaces_an_existing_file_and_leaves_no_temporary_files() {
    let dir = temp_dir("atomic_replace");
    let path = dir.join("book.usheet");
    std::fs::write(&path, "old contents").unwrap();

    let mut wb = Workbook::new("Replaced");
    wb.set_cell(
        0,
        CellAddr::parse("A1").unwrap(),
        unicel_lib::core::cell::Cell::new(42.0, unicel_lib::core::units::Unit::dimensionless()),
    )
    .unwrap();
    WorkbookFile::from_workbook(&wb)
        .save_to_file(&path)
        .unwrap();

    let loaded = WorkbookFile::load_from_file(&path)
        .unwrap()
        .to_workbook()
        .unwrap();
    assert_eq!(loaded.name(), "Replaced");
    assert!(leftover_temp_files(&dir).is_empty());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_save_leaves_the_target_untouched_and_cleans_up() {
    let dir = temp_dir("atomic_failure");
    // The target is a non-empty directory: the final rename must fail.
    let target = dir.join("book.usheet");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("keep.txt"), "precious").unwrap();

    let wb = Workbook::new("t");
    assert!(WorkbookFile::from_workbook(&wb)
        .save_to_file(&target)
        .is_err());
    assert_eq!(
        std::fs::read_to_string(target.join("keep.txt")).unwrap(),
        "precious"
    );
    assert!(leftover_temp_files(&dir).is_empty());

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// Versions and metadata (defect 6)
// ---------------------------------------------------------------------------

#[test]
fn versions_are_checked_by_major_number() {
    assert_eq!(check_format_version("1.0").unwrap(), None);
    assert_eq!(check_format_version("1").unwrap(), None);
    let newer = check_format_version("1.7").unwrap().expect("a warning");
    assert!(newer.message.contains("1.7"));
    for bad in ["2.0", "0.9", "99.99", "abc", "", "1.x"] {
        assert!(check_format_version(bad).is_err(), "{bad} accepted");
    }
}

#[test]
fn a_newer_minor_version_loads_with_a_warning_and_a_newer_major_does_not_load() {
    let dir = temp_dir("versions");
    let sheet = r#"{"name": "S", "cells": {}}"#;

    let newer_minor = dir.join("minor.usheet");
    std::fs::write(&newer_minor, file_json("1.3", sheet, "")).unwrap();
    let (_, warnings) = WorkbookFile::load_from_file(&newer_minor)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("1.3"));

    let newer_major = dir.join("major.usheet");
    std::fs::write(&newer_major, file_json("2.0", sheet, "")).unwrap();
    let error = WorkbookFile::load_from_file(&newer_major).unwrap_err();
    assert!(error.to_string().contains("2.0"), "{error}");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn saving_keeps_the_original_creation_time_and_writes_the_current_version() {
    let json = file_json("1.0", r#"{"name": "S", "cells": {}}"#, "");
    let wb = WorkbookFile::from_json(&json)
        .unwrap()
        .to_workbook()
        .unwrap();
    assert_eq!(wb.created_at(), Some("2024-01-02T03:04:05+00:00"));

    let saved = WorkbookFile::from_workbook(&wb).to_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(value["metadata"]["created_at"], "2024-01-02T03:04:05+00:00");
    assert_ne!(
        value["metadata"]["modified_at"],
        "2024-01-02T03:04:05+00:00"
    );
    assert_eq!(value["version"], "1.1");
}

// ---------------------------------------------------------------------------
// Dirty flag (defect 7)
// ---------------------------------------------------------------------------

fn is_dirty(state: &AppState) -> bool {
    get_workbook_info_impl(state).unwrap().is_dirty
}

#[test]
fn the_dirty_flag_follows_edits_saves_and_loads() {
    let dir = temp_dir("dirty");
    let path = dir.join("dirty.usheet");

    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    assert!(!is_dirty(&state));

    set_cell_impl(&state, None, "A1".into(), "5 m".into()).unwrap();
    assert!(is_dirty(&state), "editing a cell marks the workbook dirty");

    save_workbook_impl(&state, path_string(&path)).unwrap();
    assert!(!is_dirty(&state), "saving marks it clean");

    set_column_width_impl(&state, None, "A".into(), 120.0).unwrap();
    assert!(is_dirty(&state), "resizing a column is an unsaved change");
    save_workbook_impl(&state, path_string(&path)).unwrap();

    delete_row_impl(&state, None, 3).unwrap();
    assert!(is_dirty(&state), "a structural edit marks it dirty");

    let loaded = AppState::default();
    load_workbook_impl(&loaded, path_string(&path)).unwrap();
    assert!(!is_dirty(&loaded), "a freshly loaded workbook is clean");

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// The example workbooks round-trip unchanged
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
struct CellSnapshot {
    value: String,
    storage_unit: String,
    display_unit: String,
    formula: Option<String>,
    warning: Option<String>,
}

#[derive(Debug, PartialEq)]
struct SheetSnapshot {
    name: String,
    cells: BTreeMap<String, CellSnapshot>,
    column_widths: BTreeMap<String, u64>,
    row_heights: BTreeMap<usize, u64>,
}

fn is_volatile(formula: &str) -> bool {
    let upper = formula.to_uppercase();
    ["RAND", "NOW(", "TODAY("].iter().any(|f| upper.contains(f))
}

fn snapshot(wb: &Workbook) -> (Vec<SheetSnapshot>, BTreeMap<String, (usize, String)>) {
    let sheets = (0..wb.sheet_count())
        .map(|i| {
            let sheet = wb.get_sheet(i).unwrap();
            let cells = sheet
                .cell_addresses()
                .into_iter()
                .map(|addr| {
                    let cell = sheet.get(&addr).unwrap();
                    let volatile = cell.formula().is_some_and(is_volatile);
                    let value = if volatile {
                        "<volatile>".to_string()
                    } else {
                        match cell.value() {
                            CellValue::Number(n) => format!("{:?}", n.to_bits()),
                            other => format!("{other:?}"),
                        }
                    };
                    (
                        addr.to_string(),
                        CellSnapshot {
                            value,
                            storage_unit: cell.storage_unit().canonical().to_string(),
                            display_unit: cell.display_unit().canonical().to_string(),
                            formula: cell.formula().map(str::to_string),
                            warning: cell.warning().map(str::to_string),
                        },
                    )
                })
                .collect();
            SheetSnapshot {
                name: sheet.name().to_string(),
                cells,
                column_widths: sheet
                    .get_all_column_widths()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.to_bits()))
                    .collect(),
                row_heights: sheet
                    .get_all_row_heights()
                    .iter()
                    .map(|(k, v)| (*k, v.to_bits()))
                    .collect(),
            }
        })
        .collect();
    let names = wb
        .list_named_ranges()
        .into_iter()
        .map(|(name, sheet, addr)| (name, (sheet, addr.to_string())))
        .collect();
    (sheets, names)
}

#[test]
fn every_example_workbook_loads_without_warnings_and_round_trips() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&examples)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "usheet"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no examples found in {examples:?}");

    let dir = temp_dir("examples");
    for path in files {
        let label = path.file_name().unwrap().to_string_lossy().into_owned();
        let (first, warnings) = WorkbookFile::load_from_file(&path)
            .unwrap()
            .to_workbook_with_warnings()
            .unwrap();
        assert!(warnings.is_empty(), "{label}: {warnings:#?}");
        assert!(!first.is_dirty(), "{label} loads dirty");

        let copy = dir.join(&label);
        WorkbookFile::from_workbook(&first)
            .save_to_file(&copy)
            .unwrap();
        let (second, warnings) = WorkbookFile::load_from_file(&copy)
            .unwrap()
            .to_workbook_with_warnings()
            .unwrap();
        assert!(warnings.is_empty(), "{label} after saving: {warnings:#?}");

        assert_eq!(snapshot(&first), snapshot(&second), "{label}");
        assert_eq!(first.created_at(), second.created_at(), "{label}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// Format 1.1: booleans
// ---------------------------------------------------------------------------

#[test]
fn format_1_1_is_the_current_minor_and_1_0_is_still_read() {
    assert_eq!(check_format_version("1.1").unwrap(), None);
    assert_eq!(check_format_version("1.0").unwrap(), None);
    let newer = check_format_version("1.2").unwrap().expect("a warning");
    assert!(newer.message.contains("1.2"), "{newer:?}");
}

/// A file written as format 1.0 (no booleans) loads without a warning,
/// saves as 1.1 with every cell written as before, and loads again the same.
#[test]
fn an_older_minor_file_round_trips() {
    // Numbers written as serde writes them (`2.0`), so the JSON compares.
    let cell = |value: &str, unit: &str, formula: &str| {
        format!(
            r#"{{"value": {value}, "storage_unit": "{unit}", "display_unit": null, "formula": {formula}, "warning": null}}"#
        )
    };
    let cells = format!(
        r#"{{"name": "S", "cells": {{"A1": {}, "A2": {}, "A3": {}, "A4": {}}}}}"#,
        cell(r#"{"type": "Number", "value": 2.0}"#, "", "null"),
        cell(r#"{"type": "Number", "value": 25.0}"#, "m", r#""=A1*A4""#),
        cell(r#"{"type": "Text", "text": "TRUE story"}"#, "", "null"),
        cell(r#"{"type": "Number", "value": 12.5}"#, "m", "null"),
    );
    let old = file_json("1.0", &cells, "");
    let (wb, warnings) = WorkbookFile::from_json(&old)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");

    let saved = WorkbookFile::from_workbook(&wb).to_json().unwrap();
    let old_json: serde_json::Value = serde_json::from_str(&old).unwrap();
    let new_json: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(new_json["version"], "1.1");
    assert_eq!(
        old_json["workbook"]["sheets"][0]["cells"], new_json["workbook"]["sheets"][0]["cells"],
        "every cell is written as format 1.0 wrote it"
    );

    let again = WorkbookFile::from_json(&saved)
        .unwrap()
        .to_workbook()
        .unwrap();
    let sheet = again.get_sheet(0).unwrap();
    let value = |a1: &str| {
        sheet
            .get(&CellAddr::parse(a1).unwrap())
            .unwrap()
            .value()
            .clone()
    };
    assert_eq!(value("A1"), CellValue::Number(2.0));
    assert_eq!(value("A2"), CellValue::Number(25.0));
    assert_eq!(value("A3"), CellValue::Text("TRUE story".into()));
}

/// Boolean cells, typed and computed, round-trip through a file.
#[test]
fn booleans_round_trip_through_a_file() {
    let dir = temp_dir("booleans");
    let path = dir.join("flags.usheet");
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "TRUE".into()).unwrap();
    set_cell_impl(&state, None, "A2".into(), "false".into()).unwrap();
    set_cell_impl(&state, None, "A3".into(), "=OR(A1, A2)".into()).unwrap();
    save_workbook_impl(&state, path_string(&path)).unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["version"], "1.1");
    assert_eq!(
        json["workbook"]["sheets"][0]["cells"]["A1"]["value"],
        serde_json::json!({"type": "Boolean", "value": true})
    );

    let loaded = AppState::default();
    load_workbook_impl(&loaded, path_string(&path)).unwrap();
    assert!(get_load_warnings_impl(&loaded).unwrap().is_empty());
    let values: BTreeMap<String, CellValueData> = get_sheet_cells_impl(&loaded, None)
        .unwrap()
        .into_iter()
        .map(|(a, d)| (a, d.value))
        .collect();
    assert!(matches!(
        values["A1"],
        CellValueData::Boolean { value: true }
    ));
    assert!(matches!(
        values["A2"],
        CellValueData::Boolean { value: false }
    ));
    assert!(matches!(
        values["A3"],
        CellValueData::Boolean { value: true }
    ));
    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// Format 1.1: number formats (dates)
// ---------------------------------------------------------------------------

/// A cell's date format is saved (absent for General) and loads back; an
/// unknown format from a newer file shows the number as General.
#[test]
fn date_formats_round_trip_through_a_file() {
    let dir = temp_dir("date_formats");
    let path = dir.join("dates.usheet");
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "A1".into(), "2024-01-31".into()).unwrap();
    set_cell_impl(&state, None, "A2".into(), "=A1 + 1".into()).unwrap();
    set_cell_impl(&state, None, "A3".into(), "08:15".into()).unwrap();
    set_cell_impl(&state, None, "A4".into(), "7".into()).unwrap();
    save_workbook_impl(&state, path_string(&path)).unwrap();

    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let cells = &json["workbook"]["sheets"][0]["cells"];
    assert_eq!(cells["A1"]["format"], "date");
    assert_eq!(cells["A2"]["format"], "date");
    assert_eq!(cells["A3"]["format"], "time");
    assert!(cells["A4"].get("format").is_none());

    let loaded = AppState::default();
    load_workbook_impl(&loaded, path_string(&path)).unwrap();
    let shown: BTreeMap<String, String> = get_sheet_cells_impl(&loaded, None)
        .unwrap()
        .into_iter()
        .map(|(a, d)| (a, d.display_text))
        .collect();
    assert_eq!(shown["A1"], "2024-01-31");
    assert_eq!(shown["A2"], "2024-02-01");
    assert_eq!(shown["A3"], "08:15:00");
    assert_eq!(shown["A4"], "7");

    let newer = file_json(
        "1.4",
        r#"{"name": "S", "cells": {"A1": {"value": {"type": "Number", "value": 45322.0}, "storage_unit": "", "display_unit": null, "formula": null, "warning": null, "format": "fancy"}}}"#,
        "",
    );
    let (wb, warnings) = WorkbookFile::from_json(&newer)
        .unwrap()
        .to_workbook_with_warnings()
        .unwrap();
    assert_eq!(
        warnings.len(),
        1,
        "only the newer-version warning: {warnings:?}"
    );
    let cell = wb
        .get_sheet(0)
        .unwrap()
        .get(&CellAddr::parse("A1").unwrap())
        .unwrap();
    assert_eq!(cell.as_number(), Some(45322.0));
    assert!(cell.format().is_general());
    let _ = std::fs::remove_dir_all(dir);
}
