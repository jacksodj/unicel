//! Structural rewrites of formula ASTs.
//!
//! When rows or columns are inserted or deleted, every formula that refers to
//! a moved cell has to be rewritten. These functions do that on the AST and
//! never touch cell storage. They are all [`Expr::map_cell_refs`] with a
//! different rule for one reference, so a new AST node needs no change here.

use super::ast::Expr;
use crate::core::address::{column_to_number, number_to_column};

/// What a reference to a deleted row or column turns into.
const REF_ERROR: &str = "#REF!";

fn cell(col: impl Into<String>, row: usize) -> Expr {
    Expr::CellRef {
        col: col.into(),
        row,
    }
}

/// Shift references to columns at or after `from_col` (1-based) by `offset`.
pub fn shift_expr_columns(expr: &Expr, from_col: usize, offset: isize) -> Expr {
    expr.map_cell_refs(&|col, row| {
        let shifted = column_to_number(col)
            .ok()
            .filter(|&number| number >= from_col)
            .and_then(|number| usize::try_from(number as isize + offset).ok())
            .and_then(|number| number_to_column(number).ok());
        cell(shifted.unwrap_or_else(|| col.to_string()), row)
    })
}

/// Shift references to rows at or after `from_row` by `offset`.
pub fn shift_expr_rows(expr: &Expr, from_row: usize, offset: isize) -> Expr {
    expr.map_cell_refs(&|col, row| {
        let shifted = if row >= from_row {
            usize::try_from(row as isize + offset).unwrap_or(row)
        } else {
            row
        };
        cell(col, shifted)
    })
}

/// Rewrite references after column `deleted_col` (1-based) is removed:
/// references to it become `#REF!`, references to later columns move left.
pub fn delete_column_in_expr(expr: &Expr, deleted_col: usize) -> Expr {
    expr.map_cell_refs(&|col, row| match column_to_number(col) {
        Ok(number) if number == deleted_col => Expr::String(REF_ERROR.to_string()),
        Ok(number) if number > deleted_col => match number_to_column(number - 1) {
            Ok(new_col) => cell(new_col, row),
            Err(_) => cell(col, row),
        },
        _ => cell(col, row),
    })
}

/// Rewrite references after row `deleted_row` is removed: references to it
/// become `#REF!`, references to later rows move up.
pub fn delete_row_in_expr(expr: &Expr, deleted_row: usize) -> Expr {
    expr.map_cell_refs(&|col, row| {
        if row == deleted_row {
            Expr::String(REF_ERROR.to_string())
        } else if row > deleted_row {
            cell(col, row - 1)
        } else {
            cell(col, row)
        }
    })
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
            "((A1 + C1) + SUM(C2:D3))"
        );
    }

    #[test]
    fn row_shift_moves_only_rows_at_or_after_the_insert() {
        assert_eq!(
            rewritten("=A1*A2^A3", |e| shift_expr_rows(e, 2, 1)),
            "(A1 * (A3 ^ A4))"
        );
    }

    #[test]
    fn deleting_marks_direct_references_and_closes_the_gap() {
        assert_eq!(
            rewritten("=A1&B1&C1", |e| delete_column_in_expr(e, 2)),
            "((A1 & \"#REF!\") & B1)"
        );
        assert_eq!(
            rewritten("=IF(A1>A2, A3, 0)", |e| delete_row_in_expr(e, 2)),
            "IF((A1 > \"#REF!\"), A2, 0)"
        );
    }
}
