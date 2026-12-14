//! Inserting and deleting rows and columns through the command layer:
//! formulas follow their cells and results are recalculated.

use unicel_app::{AppState, CellData, CellValueData};

fn sheet(entries: &[(&str, &str)]) -> AppState {
    let state = AppState::default();
    state.create_workbook("test".to_string()).unwrap();
    for (address, value) in entries {
        state
            .set_cell(None, address.to_string(), value.to_string(), None)
            .unwrap();
    }
    state
}

fn cell(state: &AppState, address: &str) -> CellData {
    state
        .get_sheet_cells(None)
        .unwrap()
        .into_iter()
        .find(|(a, _)| a == address)
        .map(|(_, data)| data)
        .unwrap_or_else(|| panic!("no cell at {address}"))
}

fn number(state: &AppState, address: &str) -> f64 {
    match cell(state, address).value {
        CellValueData::Number { value } => value,
        other => panic!("{address} is not a number: {other:?}"),
    }
}

#[test]
fn deleting_a_row_inside_a_range_recalculates_the_total() {
    let state = sheet(&[
        ("A1", "1 m"),
        ("A2", "2 m"),
        ("A3", "3 m"),
        ("A4", "=SUM(A1:A3)"),
    ]);
    assert_eq!(number(&state, "A4"), 6.0);

    state.delete_row(None, 2).unwrap();

    // The total moved up a row and no longer includes the deleted 2 m.
    assert_eq!(number(&state, "A3"), 4.0);
    assert_eq!(cell(&state, "A3").storage_unit, "m");
}

#[test]
fn inserting_a_row_keeps_results_and_moves_the_formula() {
    let state = sheet(&[("A1", "1 m"), ("A2", "50 cm"), ("A3", "=A1 + A2")]);
    assert_eq!(number(&state, "A3"), 1.5);

    state.insert_row_before(None, 2).unwrap();

    assert_eq!(number(&state, "A4"), 1.5);
    assert_eq!(cell(&state, "A4").formula.as_deref(), Some("=A1 + A3"));
    assert_eq!(cell(&state, "A4").warning, None);
}

#[test]
fn a_blank_row_inserted_into_a_counted_range_is_counted() {
    let state = sheet(&[("A1", "1"), ("A2", "2"), ("B1", "=COUNTBLANK(A1:A2)")]);
    assert_eq!(number(&state, "B1"), 0.0);

    state.insert_row_before(None, 2).unwrap();

    assert_eq!(number(&state, "B1"), 1.0);
}

#[test]
fn deleting_the_last_row_of_a_range_shrinks_it() {
    let state = sheet(&[
        ("A1", "1 m"),
        ("A2", "2 m"),
        ("A3", "3 m"),
        ("A4", "=SUM(A1:A3)"),
    ]);
    state.delete_row(None, 3).unwrap();
    assert_eq!(cell(&state, "A3").formula.as_deref(), Some("=SUM(A1:A2)"));
    assert_eq!(number(&state, "A3"), 3.0);
}

#[test]
fn a_formula_that_referred_to_a_deleted_row_is_a_reference_error() {
    let state = sheet(&[("A1", "1 m"), ("A2", "2 m"), ("A3", "=A1 + A2")]);
    state.delete_row(None, 2).unwrap();
    let total = cell(&state, "A2");
    assert_eq!(total.formula.as_deref(), Some("=A1 + #REF!"));
    assert!(
        matches!(total.value, CellValueData::Error { .. }),
        "{:?}",
        total.value
    );
}
