//! What the command layer sends the frontend so it does not re-implement
//! backend rules: display and edit text for each cell, a bare number keeping
//! the unit of the cell it is typed over, the unit list for the preferences,
//! and an explicit sheet for the commands that act on cells, structure and
//! sizes.

use unicel_lib::commands::workbook::{
    add_sheet_impl, create_workbook_impl, delete_row_impl, get_all_column_widths_impl,
    get_all_row_heights_impl, get_base_units_in_use_impl, get_cells_with_base_unit_impl,
    get_column_width_impl, get_debug_export_impl, get_row_height_impl, get_sheet_cells_impl,
    get_units_in_use_impl, insert_column_after_impl, insert_column_before_impl,
    insert_row_after_impl, insert_row_before_impl, list_units_impl, set_cell_as_typed_impl,
    set_cell_impl, set_column_width_impl, set_display_mode_impl, set_row_height_impl,
    update_unit_preferences_impl, AppState, CellData, CellValueData,
};
use unicel_lib::commands::workbook::{delete_column_impl, get_unit_preferences_impl};
use unicel_lib::commands::ErrorKind;

fn workbook(entries: &[(&str, &str)]) -> AppState {
    let state = AppState::default();
    create_workbook_impl(&state, "test".to_string()).unwrap();
    for (address, value) in entries {
        set_cell_impl(&state, None, address.to_string(), value.to_string()).unwrap();
    }
    state
}

fn cell_on(state: &AppState, sheet: Option<usize>, address: &str) -> Option<CellData> {
    get_sheet_cells_impl(state, sheet)
        .unwrap()
        .into_iter()
        .find(|(a, _)| a == address)
        .map(|(_, data)| data)
}

fn cell(state: &AppState, address: &str) -> CellData {
    cell_on(state, None, address).unwrap_or_else(|| panic!("no cell at {address}"))
}

fn number_and_unit(data: &CellData) -> (f64, String) {
    match data.value {
        CellValueData::Number { value } => (value, data.storage_unit.clone()),
        ref other => panic!("not a number: {other:?}"),
    }
}

// ---- display and edit text ----

#[test]
fn cells_carry_display_and_edit_text() {
    let state = workbook(&[
        ("A1", "1234.5 USD"),
        ("A2", "7%"),
        ("A3", "100 m"),
        ("A4", "=A3 * 2"),
        ("A5", "Label"),
        ("A6", "=1/0"),
        ("A7", "0.1"),
    ]);
    let texts = |address: &str| {
        let data = cell(&state, address);
        (data.display_text, data.edit_text)
    };
    assert_eq!(texts("A1"), ("1,234.50 USD".into(), "1234.5 USD".into()));
    assert_eq!(texts("A2"), ("7.00%".into(), "7%".into()));
    assert_eq!(texts("A3"), ("100 m".into(), "100 m".into()));
    assert_eq!(texts("A4"), ("200 m".into(), "=A3 * 2".into()));
    assert_eq!(texts("A5"), ("Label".into(), "Label".into()));
    let (shown, edit) = texts("A6");
    assert!(shown.starts_with("#ERROR: "), "{shown}");
    assert_eq!(edit, "=1/0");
    assert_eq!(texts("A7"), ("0.1".into(), "0.1".into()));
}

#[test]
fn display_text_follows_the_display_mode_and_edit_text_the_storage_unit() {
    let state = workbook(&[("A1", "1 m")]);
    set_display_mode_impl(&state, "Imperial".to_string()).unwrap();
    let data = cell(&state, "A1");
    assert_eq!(data.display_unit.as_deref(), Some("ft"));
    assert!(data.display_text.ends_with(" ft"), "{}", data.display_text);
    assert!(
        data.display_text.starts_with("3.28"),
        "{}",
        data.display_text
    );
    assert_eq!(data.edit_text, "1 m");
}

#[test]
fn every_currency_the_workbook_shows_is_money() {
    let state = workbook(&[("A1", "1000 USD")]);
    let mut preferences = get_unit_preferences_impl(&state).unwrap();
    preferences.currency = "JPY".to_string();
    update_unit_preferences_impl(&state, preferences).unwrap();
    set_display_mode_impl(&state, "Metric".to_string()).unwrap();

    let data = cell(&state, "A1");
    assert_eq!(data.display_unit.as_deref(), Some("JPY"));
    assert_eq!(data.display_text, "149,500.00 JPY");
}

#[test]
fn the_new_fields_are_part_of_the_wire_format() {
    let state = workbook(&[("A1", "5 m")]);
    let json = serde_json::to_value(cell(&state, "A1")).unwrap();
    assert_eq!(json["display_text"], "5 m");
    assert_eq!(json["edit_text"], "5 m");
    // The existing fields are unchanged.
    for field in [
        "value",
        "storage_unit",
        "display_unit",
        "formula",
        "warning",
    ] {
        assert!(json.get(field).is_some(), "{field}");
    }
}

// ---- a bare number keeps the unit of the cell it replaces ----

#[test]
fn a_bare_number_typed_over_a_number_keeps_its_unit() {
    let state = workbook(&[("A1", "10 m"), ("A2", "15%"), ("A3", "5 kg*m/s^2")]);
    set_cell_impl(&state, None, "A1".into(), "42".into()).unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A1")), (42.0, "m".into()));

    set_cell_impl(&state, None, "A2".into(), "20".into()).unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A2")), (0.2, "%".into()));

    // A compound unit is kept as stored. The frontend used to append the
    // formatted unit text, `kg*m/s²`, which reads as kilograms, metres and a
    // custom unit `s²`.
    set_cell_impl(&state, None, "A3".into(), "3".into()).unwrap();
    let data = cell(&state, "A3");
    assert_eq!(number_and_unit(&data).0, 3.0);
    // The editor shows the unit as stored, so committing it unchanged
    // gives the same unit back.
    assert_eq!(data.edit_text, "3 kg*m/s^2");
    assert_eq!(
        get_units_in_use_impl(&state, None).unwrap(),
        ["%", "kg", "kg*m/s^2", "m", "m/s^2"]
    );
}

#[test]
fn a_typed_unit_or_a_formula_replaces_the_old_unit() {
    let state = workbook(&[("A1", "10 m"), ("A2", "10 m")]);
    set_cell_impl(&state, None, "A1".into(), "42 ft".into()).unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A1")), (42.0, "ft".into()));
    set_cell_impl(&state, None, "A2".into(), "=2".into()).unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A2")), (2.0, "".into()));
}

#[test]
fn a_formula_cell_does_not_lend_its_unit() {
    let state = workbook(&[("A1", "10 m"), ("A2", "=A1 * 2")]);
    set_cell_impl(&state, None, "A2".into(), "42".into()).unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A2")), (42.0, "".into()));
}

#[test]
fn as_typed_ignores_the_old_unit() {
    let state = workbook(&[("A1", "10 m")]);
    set_cell_as_typed_impl(&state, None, "A1".into(), "42".into()).unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A1")), (42.0, "".into()));
}

// ---- unit list ----

#[test]
fn the_unit_list_is_grouped_by_dimension_with_labels() {
    let json = serde_json::to_value(list_units_impl()).unwrap();
    let groups = json.as_array().unwrap();
    assert_eq!(groups[0]["dimension"], "Length");
    let first = &groups[0]["units"][0];
    assert_eq!(first["symbol"], "mm");
    assert_eq!(first["label"], "Millimeter (mm)");
    assert_eq!(first["system"], "metric");
    let time = groups.iter().find(|g| g["dimension"] == "Time").unwrap();
    assert!(time["units"][0]["system"].is_null());
}

// ---- the sheet a command acts on ----

/// Two sheets; the first is active. Sheet 2 has `B2 = 7 s`.
fn two_sheets() -> AppState {
    let state = workbook(&[("A1", "1 m")]);
    let second = add_sheet_impl(&state).unwrap();
    assert_eq!(second, 1);
    set_cell_impl(&state, Some(1), "B2".into(), "7 s".into()).unwrap();
    state
}

#[test]
fn cells_are_read_and_written_on_the_sheet_asked_for() {
    let state = two_sheets();
    assert!(
        cell_on(&state, None, "B2").is_none(),
        "written to the active sheet"
    );
    assert_eq!(
        number_and_unit(&cell_on(&state, Some(1), "B2").unwrap()),
        (7.0, "s".into())
    );
    assert!(cell_on(&state, Some(1), "A1").is_none());
    assert!(cell_on(&state, Some(0), "A1").is_some());

    // The unit lookups follow the same sheet.
    assert_eq!(get_units_in_use_impl(&state, Some(1)).unwrap(), ["s"]);
    assert_eq!(get_base_units_in_use_impl(&state, Some(0)).unwrap(), ["m"]);
    assert_eq!(
        get_cells_with_base_unit_impl(&state, Some(1), "s").unwrap(),
        ["B2"]
    );
    let debug = get_debug_export_impl(&state, Some(1), None, None).unwrap();
    assert!(debug.contains("B2: 7 s"), "{debug}");
    assert!(!debug.contains("A1:"), "{debug}");
}

#[test]
fn structural_edits_change_only_the_sheet_asked_for() {
    let state = two_sheets();
    insert_row_before_impl(&state, Some(1), 1).unwrap();
    assert!(cell_on(&state, Some(1), "B3").is_some());
    assert!(
        cell_on(&state, Some(0), "A1").is_some(),
        "the active sheet moved"
    );

    insert_column_before_impl(&state, Some(1), "A".into()).unwrap();
    assert!(cell_on(&state, Some(1), "C3").is_some());
    insert_row_after_impl(&state, Some(1), 5).unwrap();
    insert_column_after_impl(&state, Some(1), "E".into()).unwrap();
    delete_row_impl(&state, Some(1), 1).unwrap();
    delete_column_impl(&state, Some(1), "A".into()).unwrap();
    assert!(cell_on(&state, Some(1), "B2").is_some());
    assert!(cell_on(&state, Some(0), "A1").is_some());
}

#[test]
fn sizes_are_kept_per_sheet() {
    let state = two_sheets();
    set_column_width_impl(&state, Some(1), "B".into(), 150.0).unwrap();
    set_row_height_impl(&state, Some(1), 2, 40.0).unwrap();

    assert_eq!(
        get_column_width_impl(&state, Some(1), "B".into()).unwrap(),
        Some(150.0)
    );
    assert_eq!(get_row_height_impl(&state, Some(1), 2).unwrap(), Some(40.0));
    assert_eq!(
        get_column_width_impl(&state, None, "B".into()).unwrap(),
        None
    );
    assert!(get_all_column_widths_impl(&state, Some(0))
        .unwrap()
        .is_empty());
    assert_eq!(get_all_row_heights_impl(&state, Some(1)).unwrap().len(), 1);
}

#[test]
fn a_sheet_index_past_the_last_sheet_is_sheet_not_found() {
    let state = two_sheets();
    let kind = |result: Result<(), unicel_lib::commands::CommandError>| result.unwrap_err().kind;
    assert_eq!(
        get_sheet_cells_impl(&state, Some(2)).unwrap_err().kind,
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        set_cell_impl(&state, Some(2), "A1".into(), "1".into())
            .unwrap_err()
            .kind,
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        kind(insert_row_before_impl(&state, Some(9), 1)),
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        kind(set_column_width_impl(&state, Some(2), "A".into(), 10.0)),
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        get_all_row_heights_impl(&state, Some(2)).unwrap_err().kind,
        ErrorKind::SheetNotFound
    );
}
