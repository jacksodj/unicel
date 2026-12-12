//! What a formula reads, as the dependency graphs need it.

use crate::core::address::{CellAddr, CellRange};
use crate::core::formula::Expr;

/// One thing a formula reads.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Reference<'e> {
    /// A single cell, on the formula's own sheet (`sheet` is `None`) or on
    /// the sheet named as written (`Sheet2!A1`).
    Cell {
        sheet: Option<&'e str>,
        addr: CellAddr,
    },
    /// A rectangle, on the formula's own sheet or a named one.
    Range {
        sheet: Option<&'e str>,
        range: CellRange,
    },
    /// A named reference.
    Name(&'e str),
}

/// Every cell, rectangle and name a formula reads, in the order they occur
/// (repeats included). A range whose corners are not cell references, or
/// that is not a valid rectangle, reads nothing.
pub(crate) fn references(expr: &Expr) -> Vec<Reference<'_>> {
    fn visit<'e>(node: &'e Expr, found: &mut Vec<Reference<'e>>) {
        match node {
            Expr::NamedRef { name } => found.push(Reference::Name(name)),
            Expr::SheetRef { sheet, reference } => {
                found.extend(reference_to(Some(sheet.as_str()), reference));
            }
            other => found.extend(reference_to(None, other)),
        }
        for child in node.children() {
            visit(child, found);
        }
    }
    let mut found = Vec::new();
    visit(expr, &mut found);
    found
}

fn reference_to<'e>(sheet: Option<&'e str>, expr: &Expr) -> Option<Reference<'e>> {
    match expr {
        Expr::CellRef { col, row } => Some(Reference::Cell {
            sheet,
            addr: CellAddr::new(col.clone(), *row),
        }),
        Expr::Range { start, end } => match (start.as_ref(), end.as_ref()) {
            (Expr::CellRef { col: c1, row: r1 }, Expr::CellRef { col: c2, row: r2 }) => {
                CellRange::new(
                    &CellAddr::new(c1.clone(), *r1),
                    &CellAddr::new(c2.clone(), *r2),
                )
                .ok()
                .map(|range| Reference::Range { sheet, range })
            }
            _ => None,
        },
        _ => None,
    }
}
