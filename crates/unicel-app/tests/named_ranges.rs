//! Named ranges stay attached to their cells and keep formulas up to date:
//! through row and column edits, sheet deletion, renames, and on every
//! sheet that uses them.

use unicel_lib::commands::workbook::{
    create_named_range_impl, create_workbook_impl, get_named_range_impl, get_sheet_cells_impl,
    insert_column_before_impl, insert_row_before_impl, set_cell_impl, AppState, CellValueData,
};
use unicel_lib::core::cell::Cell;
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::Unit;
use unicel_lib::core::workbook::{StructuralEdit, Workbook, WorkbookError};

fn addr(a1: &str) -> CellAddr {
    CellAddr::parse(a1).unwrap()
}

fn value(n: f64) -> Cell {
    Cell::new(n, Unit::dimensionless())
}

fn number(wb: &Workbook, sheet: usize, a1: &str) -> Option<f64> {
    wb.get_sheet(sheet)?.get(&addr(a1))?.as_number()
}

fn name_at(wb: &Workbook, name: &str) -> Option<(usize, String)> {
    wb.get_named_range(name).map(|(s, a)| (s, a.to_string()))
}

/// Sheet 0: x at B2, y at D4, z at A1. Sheet 1: other at B2.
fn named_workbook() -> Workbook {
    let mut wb = Workbook::new("t");
    wb.add_sheet();
    for (a1, n) in [("B2", 2.0), ("D4", 4.0), ("A1", 1.0)] {
        wb.set_cell(0, addr(a1), value(n)).unwrap();
    }
    wb.set_cell(1, addr("B2"), value(9.0)).unwrap();
    wb.create_named_range("x", 0, addr("B2")).unwrap();
    wb.create_named_range("y", 0, addr("D4")).unwrap();
    wb.create_named_range("z", 0, addr("A1")).unwrap();
    wb.create_named_range("other", 1, addr("B2")).unwrap();
    wb
}

#[test]
fn inserting_rows_and_columns_moves_names_with_their_cells() {
    let mut wb = named_workbook();

    assert!(wb.insert_row_before(0, 2).unwrap().is_empty());
    assert_eq!(name_at(&wb, "x"), Some((0, "B3".into())));
    assert_eq!(name_at(&wb, "y"), Some((0, "D5".into())));
    assert_eq!(name_at(&wb, "z"), Some((0, "A1".into())));
    // A name on another sheet does not move.
    assert_eq!(name_at(&wb, "other"), Some((1, "B2".into())));

    wb.insert_row_after(0, 3).unwrap();
    assert_eq!(name_at(&wb, "x"), Some((0, "B3".into())));
    assert_eq!(name_at(&wb, "y"), Some((0, "D6".into())));

    wb.insert_column_before(0, "B").unwrap();
    assert_eq!(name_at(&wb, "x"), Some((0, "C3".into())));
    assert_eq!(name_at(&wb, "y"), Some((0, "E6".into())));
    assert_eq!(name_at(&wb, "z"), Some((0, "A1".into())));

    wb.insert_column_after(0, "C").unwrap();
    assert_eq!(name_at(&wb, "x"), Some((0, "C3".into())));
    assert_eq!(name_at(&wb, "y"), Some((0, "F6".into())));

    // Every name still reads the value it was given.
    assert_eq!(number(&wb, 0, "C3"), Some(2.0));
    assert_eq!(number(&wb, 0, "F6"), Some(4.0));
    assert!(wb.is_dirty());
}

#[test]
fn deleting_a_row_or_column_removes_names_on_it_and_shifts_the_rest() {
    let mut wb = named_workbook();

    assert_eq!(wb.delete_row(0, 2).unwrap(), vec!["x".to_string()]);
    assert_eq!(name_at(&wb, "x"), None);
    assert_eq!(name_at(&wb, "y"), Some((0, "D3".into())));
    assert_eq!(name_at(&wb, "z"), Some((0, "A1".into())));

    assert_eq!(wb.delete_column(0, "A").unwrap(), vec!["z".to_string()]);
    assert_eq!(name_at(&wb, "y"), Some((0, "C3".into())));
    assert_eq!(name_at(&wb, "other"), Some((1, "B2".into())));
}

#[test]
fn structural_edits_reject_row_zero_and_bad_columns() {
    let mut wb = named_workbook();
    assert!(wb
        .apply_structural_edit(0, StructuralEdit::DeleteRow(0))
        .is_err());
    assert!(wb
        .apply_structural_edit(0, StructuralEdit::InsertColumnBefore("1".into()))
        .is_err());
    assert!(wb.insert_row_before(5, 1).is_err());
    assert_eq!(name_at(&wb, "x"), Some((0, "B2".into())));
}

#[test]
fn a_formula_using_a_name_keeps_updating_after_a_structural_edit() {
    let mut wb = named_workbook();
    wb.set_cell(0, addr("F1"), Cell::with_formula("=x * 10"))
        .unwrap();
    assert_eq!(number(&wb, 0, "F1"), Some(20.0));

    wb.insert_row_before(0, 1).unwrap(); // x: B2 -> B3, formula F1 -> F2
    assert_eq!(number(&wb, 0, "F2"), Some(20.0));

    wb.set_cell(0, addr("B3"), value(5.0)).unwrap();
    assert_eq!(number(&wb, 0, "F2"), Some(50.0));
}

#[test]
fn deleting_a_named_cell_leaves_formulas_that_used_it_in_error() {
    let mut wb = named_workbook();
    wb.set_cell(0, addr("F1"), Cell::with_formula("=x * 10"))
        .unwrap();
    wb.delete_row(0, 2).unwrap();
    assert!(wb
        .get_sheet(0)
        .unwrap()
        .get(&addr("F1"))
        .unwrap()
        .is_error());
}

#[test]
fn the_structural_commands_move_names() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    set_cell_impl(&state, None, "B2".into(), "5".into()).unwrap();
    create_named_range_impl(&state, "x".into(), 0, "B2".into()).unwrap();

    insert_row_before_impl(&state, None, 1).unwrap();
    assert_eq!(
        get_named_range_impl(&state, "x".into())
            .unwrap()
            .cell_address,
        "B3"
    );
    insert_column_before_impl(&state, None, "A".into()).unwrap();
    assert_eq!(
        get_named_range_impl(&state, "x".into())
            .unwrap()
            .cell_address,
        "C3"
    );
}

#[test]
fn removing_a_sheet_drops_its_names_and_reindexes_later_ones() {
    let mut wb = named_workbook();
    wb.add_sheet(); // index 2
    wb.set_cell(2, addr("A1"), value(3.0)).unwrap();
    wb.create_named_range("late", 2, addr("A1")).unwrap();

    wb.remove_sheet(1).unwrap();
    assert_eq!(name_at(&wb, "other"), None);
    assert_eq!(name_at(&wb, "late"), Some((1, "A1".into())));
    assert_eq!(name_at(&wb, "x"), Some((0, "B2".into())));

    wb.remove_sheet(0).unwrap();
    assert_eq!(name_at(&wb, "x"), None);
    assert_eq!(name_at(&wb, "late"), Some((0, "A1".into())));
    assert_eq!(wb.resolve_named_ranges()["late"].0, 3.0);
}

#[test]
fn changing_a_named_cell_recalculates_formulas_on_other_sheets() {
    let mut wb = named_workbook();
    wb.set_cell(1, addr("C1"), Cell::with_formula("=x + other"))
        .unwrap();
    assert_eq!(number(&wb, 1, "C1"), Some(11.0));

    wb.set_cell(0, addr("B2"), value(100.0)).unwrap();
    assert_eq!(number(&wb, 1, "C1"), Some(109.0));
}

#[test]
fn a_named_formula_cell_feeds_formulas_that_use_the_name() {
    // x names a formula cell; a change upstream of it must reach x's users.
    let mut wb = Workbook::new("t");
    wb.add_sheet();
    wb.set_cell(0, addr("C1"), value(3.0)).unwrap();
    wb.set_cell(0, addr("A1"), Cell::with_formula("=C1 * 2"))
        .unwrap();
    wb.create_named_range("x", 0, addr("A1")).unwrap();
    wb.set_cell(0, addr("B1"), Cell::with_formula("=x + 1"))
        .unwrap();
    wb.set_cell(1, addr("B1"), Cell::with_formula("=x + 2"))
        .unwrap();
    assert_eq!(number(&wb, 0, "B1"), Some(7.0));

    wb.set_cell(0, addr("C1"), value(10.0)).unwrap();
    assert_eq!(number(&wb, 0, "A1"), Some(20.0));
    assert_eq!(number(&wb, 0, "B1"), Some(21.0));
    assert_eq!(number(&wb, 1, "B1"), Some(22.0));
}

#[test]
fn creating_a_name_connects_formulas_that_already_used_it() {
    let mut wb = Workbook::new("t");
    wb.set_cell(0, addr("A1"), value(4.0)).unwrap();
    wb.set_cell(0, addr("B1"), Cell::with_formula("=rate * 2"))
        .unwrap();
    assert!(wb
        .get_sheet(0)
        .unwrap()
        .get(&addr("B1"))
        .unwrap()
        .is_error());

    wb.create_named_range("rate", 0, addr("A1")).unwrap();
    assert_eq!(number(&wb, 0, "B1"), Some(8.0));

    wb.set_cell(0, addr("A1"), value(5.0)).unwrap();
    assert_eq!(number(&wb, 0, "B1"), Some(10.0));
}

#[test]
fn create_named_range_refuses_an_existing_name() {
    let mut wb = named_workbook();
    assert!(matches!(
        wb.create_named_range("x", 0, addr("C9")),
        Err(WorkbookError::NamedRangeExists(_))
    ));
    assert_eq!(name_at(&wb, "x"), Some((0, "B2".into())));

    // The command keeps its signature and now refuses too.
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();
    create_named_range_impl(&state, "x".into(), 0, "A1".into()).unwrap();
    assert!(create_named_range_impl(&state, "x".into(), 0, "A2".into()).is_err());
}

#[test]
fn a_name_that_would_close_a_cycle_is_refused() {
    let mut wb = Workbook::new("t");
    wb.set_cell(0, addr("A1"), Cell::with_formula("=w + 1"))
        .unwrap();
    assert!(matches!(
        wb.create_named_range("w", 0, addr("A1")),
        Err(WorkbookError::CircularName { .. })
    ));
    assert_eq!(name_at(&wb, "w"), None);
    assert!(wb.get_sheet(0).unwrap().circular_cells().is_empty());
}

#[test]
fn rename_named_range_validates_before_removing_the_old_name() {
    let mut wb = named_workbook();
    wb.set_cell(0, addr("F1"), Cell::with_formula("=total"))
        .unwrap();

    assert!(matches!(
        wb.rename_named_range("x", "Bad Name"),
        Err(WorkbookError::InvalidName(_))
    ));
    assert!(matches!(
        wb.rename_named_range("x", "y"),
        Err(WorkbookError::NamedRangeExists(_))
    ));
    assert!(matches!(
        wb.rename_named_range("missing", "q"),
        Err(WorkbookError::NamedRangeNotFound(_))
    ));
    assert_eq!(name_at(&wb, "x"), Some((0, "B2".into())));

    wb.rename_named_range("x", "total").unwrap();
    assert_eq!(name_at(&wb, "x"), None);
    assert_eq!(name_at(&wb, "total"), Some((0, "B2".into())));
    // A formula that already used the new name picks it up.
    assert_eq!(number(&wb, 0, "F1"), Some(2.0));
}

fn command_number(state: &AppState, a1: &str) -> Option<f64> {
    get_sheet_cells_impl(state, None)
        .unwrap()
        .into_iter()
        .find(|(a, _)| a == a1)
        .and_then(|(_, data)| match data.value {
            CellValueData::Number { value } => Some(value),
            _ => None,
        })
}

#[test]
fn a_label_is_registered_only_after_the_cell_write_succeeds() {
    let state = AppState::default();
    create_workbook_impl(&state, "t".into()).unwrap();

    // A labelled formula that reads its own label is circular: rejected,
    // and the label is not left behind.
    assert!(set_cell_impl(&state, None, "A1".into(), "loop: =loop * 2".into()).is_err());
    assert!(get_named_range_impl(&state, "loop".into()).is_err());

    set_cell_impl(&state, None, "A1".into(), "price: 10".into()).unwrap();
    set_cell_impl(&state, None, "B1".into(), "=price * 3".into()).unwrap();
    assert_eq!(command_number(&state, "B1"), Some(30.0));

    // Re-labelling the same cell is fine.
    set_cell_impl(&state, None, "A1".into(), "price: 11".into()).unwrap();
    assert_eq!(command_number(&state, "B1"), Some(33.0));

    // A label that already names another cell is refused, not moved.
    assert!(set_cell_impl(&state, None, "A2".into(), "price: 99".into()).is_err());
    assert_eq!(
        get_named_range_impl(&state, "price".into())
            .unwrap()
            .cell_address,
        "A1"
    );
}
