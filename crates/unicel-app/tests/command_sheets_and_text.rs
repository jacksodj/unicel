//! What the command layer sends the frontend so it does not re-implement
//! backend rules: display and edit text for each cell, a bare number keeping
//! the unit of the cell it is typed over, the unit list for the preferences,
//! and an explicit sheet for the commands that act on cells, structure and
//! sizes.

use unicel_app::ErrorKind;
use unicel_app::{AppState, CellData, CellValueData};

fn workbook(entries: &[(&str, &str)]) -> AppState {
    let state = AppState::default();
    state.create_workbook("test".to_string()).unwrap();
    for (address, value) in entries {
        state
            .set_cell(None, address.to_string(), value.to_string(), None)
            .unwrap();
    }
    state
}

fn cell_on(state: &AppState, sheet: Option<usize>, address: &str) -> Option<CellData> {
    state
        .get_sheet_cells(sheet)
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
    state.set_display_mode("Imperial".to_string()).unwrap();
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
    let mut preferences = state.get_unit_preferences().unwrap();
    preferences.currency = "JPY".to_string();
    state.update_unit_preferences(preferences).unwrap();
    state.set_display_mode("Metric".to_string()).unwrap();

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
    state
        .set_cell(None, "A1".into(), "42".into(), None)
        .unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A1")), (42.0, "m".into()));

    state
        .set_cell(None, "A2".into(), "20".into(), None)
        .unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A2")), (0.2, "%".into()));

    // A compound unit is kept as stored. The frontend used to append the
    // formatted unit text, `kg*m/s²`, which reads as kilograms, metres and a
    // custom unit `s²`.
    state.set_cell(None, "A3".into(), "3".into(), None).unwrap();
    let data = cell(&state, "A3");
    assert_eq!(number_and_unit(&data).0, 3.0);
    // The editor shows the unit as stored, so committing it unchanged
    // gives the same unit back.
    assert_eq!(data.edit_text, "3 kg*m/s^2");
    assert_eq!(
        state.get_units_in_use(None).unwrap(),
        ["%", "kg", "kg*m/s^2", "m", "m/s^2"]
    );
}

#[test]
fn a_typed_unit_or_a_formula_replaces_the_old_unit() {
    let state = workbook(&[("A1", "10 m"), ("A2", "10 m")]);
    state
        .set_cell(None, "A1".into(), "42 ft".into(), None)
        .unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A1")), (42.0, "ft".into()));
    state
        .set_cell(None, "A2".into(), "=2".into(), None)
        .unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A2")), (2.0, "".into()));
}

#[test]
fn a_formula_cell_does_not_lend_its_unit() {
    let state = workbook(&[("A1", "10 m"), ("A2", "=A1 * 2")]);
    state
        .set_cell(None, "A2".into(), "42".into(), None)
        .unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A2")), (42.0, "".into()));
}

#[test]
fn as_typed_ignores_the_old_unit() {
    let state = workbook(&[("A1", "10 m")]);
    state
        .set_cell(None, "A1".into(), "42".into(), Some(false))
        .unwrap();
    assert_eq!(number_and_unit(&cell(&state, "A1")), (42.0, "".into()));
}

// ---- unit list ----

#[test]
fn the_unit_list_is_grouped_by_dimension_with_labels() {
    let json = serde_json::to_value(unicel_app::list_units()).unwrap();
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
    let second = state.add_sheet().unwrap();
    assert_eq!(second, 1);
    state
        .set_cell(Some(1), "B2".into(), "7 s".into(), None)
        .unwrap();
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
    assert_eq!(state.get_units_in_use(Some(1)).unwrap(), ["s"]);
    assert_eq!(state.get_base_units_in_use(Some(0)).unwrap(), ["m"]);
    assert_eq!(
        state.get_cells_with_base_unit(Some(1), "s".into()).unwrap(),
        ["B2"]
    );
    let debug = state.debug_export(Some(1), None, None).unwrap();
    assert!(debug.contains("B2: 7 s"), "{debug}");
    assert!(!debug.contains("A1:"), "{debug}");
}

#[test]
fn structural_edits_change_only_the_sheet_asked_for() {
    let state = two_sheets();
    state.insert_row_before(Some(1), 1).unwrap();
    assert!(cell_on(&state, Some(1), "B3").is_some());
    assert!(
        cell_on(&state, Some(0), "A1").is_some(),
        "the active sheet moved"
    );

    state.insert_column_before(Some(1), "A".into()).unwrap();
    assert!(cell_on(&state, Some(1), "C3").is_some());
    state.insert_row_after(Some(1), 5).unwrap();
    state.insert_column_after(Some(1), "E".into()).unwrap();
    state.delete_row(Some(1), 1).unwrap();
    state.delete_column(Some(1), "A".into()).unwrap();
    assert!(cell_on(&state, Some(1), "B2").is_some());
    assert!(cell_on(&state, Some(0), "A1").is_some());
}

#[test]
fn sizes_are_kept_per_sheet() {
    let state = two_sheets();
    state.set_column_width(Some(1), "B".into(), 150.0).unwrap();
    state.set_row_height(Some(1), 2, 40.0).unwrap();

    assert_eq!(
        state.get_column_width(Some(1), "B".into()).unwrap(),
        Some(150.0)
    );
    assert_eq!(state.get_row_height(Some(1), 2).unwrap(), Some(40.0));
    assert_eq!(state.get_column_width(None, "B".into()).unwrap(), None);
    assert!(state.get_all_column_widths(Some(0)).unwrap().is_empty());
    assert_eq!(state.get_all_row_heights(Some(1)).unwrap().len(), 1);
}

#[test]
fn a_sheet_index_past_the_last_sheet_is_sheet_not_found() {
    let state = two_sheets();
    let kind = |result: Result<(), unicel_app::CommandError>| result.unwrap_err().kind;
    assert_eq!(
        state.get_sheet_cells(Some(2)).unwrap_err().kind,
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        state
            .set_cell(Some(2), "A1".into(), "1".into(), None)
            .unwrap_err()
            .kind,
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        kind(state.insert_row_before(Some(9), 1)),
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        kind(state.set_column_width(Some(2), "A".into(), 10.0)),
        ErrorKind::SheetNotFound
    );
    assert_eq!(
        state.get_all_row_heights(Some(2)).unwrap_err().kind,
        ErrorKind::SheetNotFound
    );
}
