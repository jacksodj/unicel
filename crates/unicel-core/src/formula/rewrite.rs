//! Structural rewrites of formula ASTs.
//!
//! When rows or columns are inserted or deleted, every formula that refers to
//! a moved cell has to be rewritten. These functions do that on the AST and
//! never touch cell storage.
//!
//! A formula can refer to the edited sheet in two ways: with unqualified
//! references, when the formula lives on that sheet, and with references
//! qualified by the sheet's name (`Sheet2!A1`), from any sheet. An
//! [`EditedSheet`] says which of a formula's references point at the
//! edited sheet; only those are rewritten. The plain functions
//! ([`shift_expr_columns`], ...) rewrite a formula's unqualified references
//! only, as for a sheet on its own.

use super::ast::{sheet_names_match, Expr};
use crate::core::address::{column_to_number, number_to_column};

fn cell(col: impl Into<String>, row: usize) -> Expr {
    Expr::CellRef {
        col: col.into(),
        row,
    }
}

/// Which references of a formula point at the sheet a structural edit
/// changes.
#[derive(Debug, Clone, Copy)]
pub struct EditedSheet<'a> {
    /// The edited sheet's name: references qualified with it (ignoring
    /// case) are rewritten.
    pub name: &'a str,
    /// Whether the formula lives on the edited sheet, so that its
    /// unqualified references are rewritten too.
    pub formula_is_on_it: bool,
}

impl EditedSheet<'_> {
    /// Unqualified references only: a formula on a sheet that knows no
    /// other sheet.
    pub const LOCAL: EditedSheet<'static> = EditedSheet {
        name: "",
        formula_is_on_it: true,
    };
}

/// Rebuild `expr`, passing every reference to the edited sheet (a cell
/// reference or a range, without its sheet qualifier) through `rewrite`.
/// A qualified reference whose rewrite is `#REF!` becomes `#REF!`.
fn rewrite_references(
    expr: &Expr,
    target: EditedSheet<'_>,
    rewrite: &dyn Fn(&Expr) -> Expr,
) -> Expr {
    match expr {
        Expr::CellRef { .. } | Expr::Range { .. } => {
            if target.formula_is_on_it {
                rewrite(expr)
            } else {
                expr.clone()
            }
        }
        Expr::SheetRef { sheet, reference } if sheet_names_match(sheet, target.name) => {
            match rewrite(reference) {
                Expr::RefError => Expr::RefError,
                moved => Expr::sheet_ref(sheet.clone(), moved),
            }
        }
        other => other.map_children(&mut |child| rewrite_references(child, target, rewrite)),
    }
}

/// Shift references to columns at or after `from_col` (1-based) by `offset`.
pub fn shift_expr_columns(expr: &Expr, from_col: usize, offset: isize) -> Expr {
    shift_columns_on(expr, EditedSheet::LOCAL, from_col, offset)
}

/// [`shift_expr_columns`] for the references that point at `target`.
pub fn shift_columns_on(
    expr: &Expr,
    target: EditedSheet<'_>,
    from_col: usize,
    offset: isize,
) -> Expr {
    rewrite_references(expr, target, &|reference| {
        reference.map_cell_refs(&|col, row| {
            let shifted = column_to_number(col)
                .ok()
                .filter(|&number| number >= from_col)
                .and_then(|number| usize::try_from(number as isize + offset).ok())
                .and_then(|number| number_to_column(number).ok());
            cell(shifted.unwrap_or_else(|| col.to_string()), row)
        })
    })
}

/// Shift references to rows at or after `from_row` by `offset`.
pub fn shift_expr_rows(expr: &Expr, from_row: usize, offset: isize) -> Expr {
    shift_rows_on(expr, EditedSheet::LOCAL, from_row, offset)
}

/// [`shift_expr_rows`] for the references that point at `target`.
pub fn shift_rows_on(expr: &Expr, target: EditedSheet<'_>, from_row: usize, offset: isize) -> Expr {
    rewrite_references(expr, target, &|reference| {
        reference.map_cell_refs(&|col, row| {
            let shifted = if row >= from_row {
                usize::try_from(row as isize + offset).unwrap_or(row)
            } else {
                row
            };
            cell(col, shifted)
        })
    })
}

/// Rewrite references after column `deleted_col` (1-based) is removed.
///
/// A reference to the deleted column becomes `#REF!` and references to
/// later columns move left. A range shrinks, as in Excel: `SUM(A1:C1)`
/// with column C deleted is `SUM(A1:B1)`; only a range that lay entirely
/// in the deleted column becomes `#REF!`.
pub fn delete_column_in_expr(expr: &Expr, deleted_col: usize) -> Expr {
    delete_column_on(expr, EditedSheet::LOCAL, deleted_col)
}

/// [`delete_column_in_expr`] for the references that point at `target`. A
/// deleted reference to another sheet (`Sheet2!B1`) becomes `#REF!` as a
/// whole.
pub fn delete_column_on(expr: &Expr, target: EditedSheet<'_>, deleted_col: usize) -> Expr {
    rewrite_references(expr, target, &|reference| {
        delete_in_reference(reference, &|col, row| {
            let number = column_to_number(col).ok()?;
            Some((Position::of(number, deleted_col), row_position(row)))
        })
    })
}

/// Rewrite references after row `deleted_row` is removed. See
/// [`delete_column_in_expr`]; rows behave the same way.
pub fn delete_row_in_expr(expr: &Expr, deleted_row: usize) -> Expr {
    delete_row_on(expr, EditedSheet::LOCAL, deleted_row)
}

/// [`delete_row_in_expr`] for the references that point at `target`.
pub fn delete_row_on(expr: &Expr, target: EditedSheet<'_>, deleted_row: usize) -> Expr {
    rewrite_references(expr, target, &|reference| {
        delete_in_reference(reference, &|col, row| {
            let number = column_to_number(col).ok()?;
            Some((Position::Kept(number), Position::of(row, deleted_row)))
        })
    })
}

/// Rewrite references to the sheet called `old` (ignoring case) to name
/// `new` instead, after the sheet is renamed. Other references are kept.
pub fn rename_sheet_in_expr(expr: &Expr, old: &str, new: &str) -> Expr {
    match expr {
        Expr::SheetRef { sheet, reference } if sheet_names_match(sheet, old) => {
            Expr::sheet_ref(new, reference.as_ref().clone())
        }
        other => other.map_children(&mut |child| rename_sheet_in_expr(child, old, new)),
    }
}

/// Turn every reference to the sheet called `name` (ignoring case) into
/// `#REF!`, after the sheet is deleted.
pub fn remove_sheet_in_expr(expr: &Expr, name: &str) -> Expr {
    match expr {
        Expr::SheetRef { sheet, .. } if sheet_names_match(sheet, name) => Expr::RefError,
        other => other.map_children(&mut |child| remove_sheet_in_expr(child, name)),
    }
}

/// Where an index (a row or a column number) ends up after a deletion.
#[derive(Clone, Copy)]
enum Position {
    /// Still there, now at this index.
    Kept(usize),
    /// It was the deleted one; what followed it now sits at this index.
    Deleted(usize),
}

impl Position {
    fn of(index: usize, deleted: usize) -> Self {
        match index.cmp(&deleted) {
            std::cmp::Ordering::Less => Position::Kept(index),
            std::cmp::Ordering::Equal => Position::Deleted(index),
            std::cmp::Ordering::Greater => Position::Kept(index - 1),
        }
    }
}

fn row_position(row: usize) -> Position {
    Position::Kept(row)
}

/// The (column, row) positions of a reference after the deletion, or `None`
/// when the reference cannot be read.
type Locate<'a> = &'a dyn Fn(&str, usize) -> Option<(Position, Position)>;

/// A cell reference or a range after a deletion (anything else is kept).
fn delete_in_reference(expr: &Expr, locate: Locate<'_>) -> Expr {
    let at = |col: usize, row: usize| number_to_column(col).ok().map(|col| cell(col, row));
    match expr {
        Expr::CellRef { col, row } => match locate(col, *row) {
            Some((Position::Kept(col), Position::Kept(row))) => {
                at(col, row).unwrap_or_else(|| expr.clone())
            }
            Some(_) => Expr::RefError,
            None => expr.clone(),
        },
        Expr::Range { start, end } => {
            let corner = |e: &Expr| match e {
                Expr::CellRef { col, row } => locate(col, *row),
                _ => None,
            };
            let (Some((c1, r1)), Some((c2, r2))) = (corner(start), corner(end)) else {
                return expr.clone();
            };
            // Along the axis of the deletion, a corner on the deleted line
            // pulls in to the neighbouring line that is still in the range.
            let span = |a: Position, b: Position| -> Option<(usize, usize)> {
                match (a, b) {
                    (Position::Kept(a), Position::Kept(b)) => Some((a, b)),
                    (Position::Deleted(_), Position::Deleted(_)) => None,
                    (Position::Deleted(a), Position::Kept(b)) => {
                        // `a` now holds the line after the deleted one.
                        Some((if b >= a { a } else { a - 1 }, b))
                    }
                    (Position::Kept(a), Position::Deleted(b)) => {
                        Some((a, if a >= b { b } else { b - 1 }))
                    }
                }
            };
            match (span(c1, c2), span(r1, r2)) {
                (Some((c1, c2)), Some((r1, r2))) => match (at(c1, r1), at(c2, r2)) {
                    (Some(start), Some(end)) => Expr::Range {
                        start: Box::new(start),
                        end: Box::new(end),
                    },
                    _ => expr.clone(),
                },
                _ => Expr::RefError,
            }
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::formula::parse_formula;

    fn rewritten(formula: &str, f: impl Fn(&Expr) -> Expr) -> String {
        f(&parse_formula(formula).unwrap()).to_string()
    }

    #[test]
    fn column_shift_moves_only_columns_at_or_after_the_insert() {
        assert_eq!(
            rewritten("=A1+B1+SUM(B2:C3)", |e| shift_expr_columns(e, 2, 1)),
            "A1 + C1 + SUM(C2:D3)"
        );
    }

    #[test]
    fn row_shift_moves_only_rows_at_or_after_the_insert() {
        assert_eq!(
            rewritten("=A1*A2^A3", |e| shift_expr_rows(e, 2, 1)),
            "A1 * A3 ^ A4"
        );
    }

    #[test]
    fn deleting_marks_direct_references_and_closes_the_gap() {
        assert_eq!(
            rewritten("=A1&B1&C1", |e| delete_column_in_expr(e, 2)),
            "A1 & #REF! & B1"
        );
        assert_eq!(
            rewritten("=IF(A1>A2, A3, 0)", |e| delete_row_in_expr(e, 2)),
            "IF(A1 > #REF!, A2, 0)"
        );
    }

    #[test]
    fn a_range_shrinks_when_a_line_at_its_edge_is_deleted() {
        // Last row, first row, a middle row.
        assert_eq!(
            rewritten("=SUM(A1:A3)", |e| delete_row_in_expr(e, 3)),
            "SUM(A1:A2)"
        );
        assert_eq!(
            rewritten("=SUM(A1:A3)", |e| delete_row_in_expr(e, 1)),
            "SUM(A1:A2)"
        );
        assert_eq!(
            rewritten("=SUM(A1:A3)", |e| delete_row_in_expr(e, 2)),
            "SUM(A1:A2)"
        );
        // Columns, and a range written backwards.
        assert_eq!(
            rewritten("=SUM(A1:C2)", |e| delete_column_in_expr(e, 3)),
            "SUM(A1:B2)"
        );
        assert_eq!(
            rewritten("=SUM(C2:A1)", |e| delete_column_in_expr(e, 3)),
            "SUM(B2:A1)"
        );
        // A range below the deleted row just moves up.
        assert_eq!(
            rewritten("=SUM(A5:B6)", |e| delete_row_in_expr(e, 2)),
            "SUM(A4:B5)"
        );
    }

    #[test]
    fn a_range_wholly_inside_the_deleted_line_is_a_reference_error() {
        assert_eq!(
            rewritten("=SUM(B1:B9) + 1", |e| delete_column_in_expr(e, 2)),
            "SUM(#REF!) + 1"
        );
        assert_eq!(
            rewritten("=SUM(A2:C2)", |e| delete_row_in_expr(e, 2)),
            "SUM(#REF!)"
        );
    }

    #[test]
    fn only_references_to_the_edited_sheet_move() {
        let on = |formula_is_on_it| EditedSheet {
            name: "Data",
            formula_is_on_it,
        };
        let formula = "=A5 + Data!A5 + data!B6 + Other!A5 + SUM(DATA!A1:A9) + SUM(A1:A9)";
        // A formula on another sheet: only its references to Data move.
        assert_eq!(
            rewritten(formula, |e| shift_rows_on(e, on(false), 2, 1)),
            "A5 + Data!A6 + data!B7 + Other!A5 + SUM(DATA!A1:A10) + SUM(A1:A9)"
        );
        // A formula on Data itself: both kinds move.
        assert_eq!(
            rewritten(formula, |e| shift_rows_on(e, on(true), 2, 1)),
            "A6 + Data!A6 + data!B7 + Other!A5 + SUM(DATA!A1:A10) + SUM(A1:A10)"
        );
        assert_eq!(
            rewritten(formula, |e| shift_columns_on(e, on(false), 1, 2)),
            "A5 + Data!C5 + data!D6 + Other!A5 + SUM(DATA!C1:C9) + SUM(A1:A9)"
        );
        // A deleted target is #REF! as a whole; ranges shrink.
        assert_eq!(
            rewritten(formula, |e| delete_row_on(e, on(false), 5)),
            "A5 + #REF! + data!B5 + Other!A5 + SUM(DATA!A1:A8) + SUM(A1:A9)"
        );
        assert_eq!(
            rewritten("=SUM('Data'!B1:B9) + 'Data'!A1", |e| delete_column_on(
                e,
                on(false),
                2
            )),
            "SUM(#REF!) + Data!A1"
        );
        // The plain functions leave qualified references alone.
        assert_eq!(
            rewritten("=A5 + Data!A5", |e| shift_expr_rows(e, 1, 1)),
            "A6 + Data!A5"
        );
    }

    #[test]
    fn renaming_and_removing_a_sheet_rewrite_its_references() {
        let formula = "=Old!A1 + OLD!B2 + Keep!A1 + SUM('old'!A1:A3) + A1";
        assert_eq!(
            rewritten(formula, |e| rename_sheet_in_expr(e, "Old", "New Name")),
            "'New Name'!A1 + 'New Name'!B2 + Keep!A1 + SUM('New Name'!A1:A3) + A1"
        );
        assert_eq!(
            rewritten(formula, |e| remove_sheet_in_expr(e, "old")),
            "#REF! + #REF! + Keep!A1 + SUM(#REF!) + A1"
        );
    }

    #[test]
    fn the_reference_error_parses_and_fails_to_evaluate() {
        use crate::core::formula::{EvalError, Evaluator};
        use crate::core::units::UnitLibrary;
        let expr = parse_formula("=1 + #REF!").unwrap();
        assert_eq!(expr.to_string(), "1 + #REF!");
        let library = UnitLibrary::new();
        let error = Evaluator::new(&library).eval(&expr).unwrap_err();
        assert!(matches!(error, EvalError::CellNotFound(_)));
        assert_eq!(error.excel_code(), "#REF!");
    }
}
