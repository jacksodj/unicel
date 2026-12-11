//! Structural rewrites of formula ASTs.
//!
//! When rows or columns are inserted or deleted, every formula that refers to
//! a moved cell has to be rewritten. These functions do that on the AST and
//! never touch cell storage.

use super::ast::Expr;
use crate::core::address::{column_to_number, number_to_column};

/// Shift columns in an expression
pub fn shift_expr_columns(expr: &Expr, from_col: usize, offset: isize) -> Expr {
    match expr {
        Expr::CellRef { col, row } => {
            if let Ok(col_num) = column_to_number(col) {
                if col_num >= from_col {
                    let new_col_num = (col_num as isize + offset) as usize;
                    if let Ok(new_col) = number_to_column(new_col_num) {
                        return Expr::CellRef {
                            col: new_col,
                            row: *row,
                        };
                    }
                }
            }
            expr.clone()
        }
        Expr::Range { start, end } => Expr::Range {
            start: Box::new(shift_expr_columns(start, from_col, offset)),
            end: Box::new(shift_expr_columns(end, from_col, offset)),
        },
        Expr::Add(left, right) => Expr::Add(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Subtract(left, right) => Expr::Subtract(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Multiply(left, right) => Expr::Multiply(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Divide(left, right) => Expr::Divide(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Negate(inner) => Expr::Negate(Box::new(shift_expr_columns(inner, from_col, offset))),
        Expr::Function { name, args } => Expr::Function {
            name: name.clone(),
            args: args
                .iter()
                .map(|arg| shift_expr_columns(arg, from_col, offset))
                .collect(),
        },
        Expr::GreaterThan(left, right) => Expr::GreaterThan(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::LessThan(left, right) => Expr::LessThan(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::GreaterOrEqual(left, right) => Expr::GreaterOrEqual(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::LessOrEqual(left, right) => Expr::LessOrEqual(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Equal(left, right) => Expr::Equal(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::NotEqual(left, right) => Expr::NotEqual(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::And(left, right) => Expr::And(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Or(left, right) => Expr::Or(
            Box::new(shift_expr_columns(left, from_col, offset)),
            Box::new(shift_expr_columns(right, from_col, offset)),
        ),
        Expr::Not(inner) => Expr::Not(Box::new(shift_expr_columns(inner, from_col, offset))),
        _ => expr.clone(),
    }
}

/// Shift rows in an expression
pub fn shift_expr_rows(expr: &Expr, from_row: usize, offset: isize) -> Expr {
    match expr {
        Expr::CellRef { col, row } => {
            if *row >= from_row {
                let new_row = (*row as isize + offset) as usize;
                return Expr::CellRef {
                    col: col.clone(),
                    row: new_row,
                };
            }
            expr.clone()
        }
        Expr::Range { start, end } => Expr::Range {
            start: Box::new(shift_expr_rows(start, from_row, offset)),
            end: Box::new(shift_expr_rows(end, from_row, offset)),
        },
        Expr::Add(left, right) => Expr::Add(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Subtract(left, right) => Expr::Subtract(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Multiply(left, right) => Expr::Multiply(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Divide(left, right) => Expr::Divide(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Negate(inner) => Expr::Negate(Box::new(shift_expr_rows(inner, from_row, offset))),
        Expr::Function { name, args } => Expr::Function {
            name: name.clone(),
            args: args
                .iter()
                .map(|arg| shift_expr_rows(arg, from_row, offset))
                .collect(),
        },
        Expr::GreaterThan(left, right) => Expr::GreaterThan(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::LessThan(left, right) => Expr::LessThan(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::GreaterOrEqual(left, right) => Expr::GreaterOrEqual(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::LessOrEqual(left, right) => Expr::LessOrEqual(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Equal(left, right) => Expr::Equal(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::NotEqual(left, right) => Expr::NotEqual(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::And(left, right) => Expr::And(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Or(left, right) => Expr::Or(
            Box::new(shift_expr_rows(left, from_row, offset)),
            Box::new(shift_expr_rows(right, from_row, offset)),
        ),
        Expr::Not(inner) => Expr::Not(Box::new(shift_expr_rows(inner, from_row, offset))),
        _ => expr.clone(),
    }
}

/// Delete a column from an expression (mark deleted refs as #REF!)
pub fn delete_column_in_expr(expr: &Expr, deleted_col: usize) -> Expr {
    match expr {
        Expr::CellRef { col, row } => {
            if let Ok(col_num) = column_to_number(col) {
                if col_num == deleted_col {
                    // Reference to deleted column becomes #REF!
                    return Expr::String("#REF!".to_string());
                } else if col_num > deleted_col {
                    // Shift left
                    if let Ok(new_col) = number_to_column(col_num - 1) {
                        return Expr::CellRef {
                            col: new_col,
                            row: *row,
                        };
                    }
                }
            }
            expr.clone()
        }
        Expr::Range { start, end } => Expr::Range {
            start: Box::new(delete_column_in_expr(start, deleted_col)),
            end: Box::new(delete_column_in_expr(end, deleted_col)),
        },
        Expr::Add(left, right) => Expr::Add(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Subtract(left, right) => Expr::Subtract(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Multiply(left, right) => Expr::Multiply(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Divide(left, right) => Expr::Divide(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Negate(inner) => Expr::Negate(Box::new(delete_column_in_expr(inner, deleted_col))),
        Expr::Function { name, args } => Expr::Function {
            name: name.clone(),
            args: args
                .iter()
                .map(|arg| delete_column_in_expr(arg, deleted_col))
                .collect(),
        },
        Expr::GreaterThan(left, right) => Expr::GreaterThan(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::LessThan(left, right) => Expr::LessThan(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::GreaterOrEqual(left, right) => Expr::GreaterOrEqual(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::LessOrEqual(left, right) => Expr::LessOrEqual(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Equal(left, right) => Expr::Equal(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::NotEqual(left, right) => Expr::NotEqual(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::And(left, right) => Expr::And(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Or(left, right) => Expr::Or(
            Box::new(delete_column_in_expr(left, deleted_col)),
            Box::new(delete_column_in_expr(right, deleted_col)),
        ),
        Expr::Not(inner) => Expr::Not(Box::new(delete_column_in_expr(inner, deleted_col))),
        _ => expr.clone(),
    }
}

/// Delete a row from an expression (mark deleted refs as #REF!)
pub fn delete_row_in_expr(expr: &Expr, deleted_row: usize) -> Expr {
    match expr {
        Expr::CellRef { col, row } => {
            if *row == deleted_row {
                // Reference to deleted row becomes #REF!
                return Expr::String("#REF!".to_string());
            } else if *row > deleted_row {
                // Shift up
                return Expr::CellRef {
                    col: col.clone(),
                    row: row - 1,
                };
            }
            expr.clone()
        }
        Expr::Range { start, end } => Expr::Range {
            start: Box::new(delete_row_in_expr(start, deleted_row)),
            end: Box::new(delete_row_in_expr(end, deleted_row)),
        },
        Expr::Add(left, right) => Expr::Add(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Subtract(left, right) => Expr::Subtract(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Multiply(left, right) => Expr::Multiply(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Divide(left, right) => Expr::Divide(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Negate(inner) => Expr::Negate(Box::new(delete_row_in_expr(inner, deleted_row))),
        Expr::Function { name, args } => Expr::Function {
            name: name.clone(),
            args: args
                .iter()
                .map(|arg| delete_row_in_expr(arg, deleted_row))
                .collect(),
        },
        Expr::GreaterThan(left, right) => Expr::GreaterThan(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::LessThan(left, right) => Expr::LessThan(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::GreaterOrEqual(left, right) => Expr::GreaterOrEqual(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::LessOrEqual(left, right) => Expr::LessOrEqual(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Equal(left, right) => Expr::Equal(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::NotEqual(left, right) => Expr::NotEqual(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::And(left, right) => Expr::And(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Or(left, right) => Expr::Or(
            Box::new(delete_row_in_expr(left, deleted_row)),
            Box::new(delete_row_in_expr(right, deleted_row)),
        ),
        Expr::Not(inner) => Expr::Not(Box::new(delete_row_in_expr(inner, deleted_row))),
        _ => expr.clone(),
    }
}
