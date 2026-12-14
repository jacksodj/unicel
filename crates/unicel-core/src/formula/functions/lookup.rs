//! Lookup and reference functions: finding values in ranges and tables.
//!
//! Lookups are unit-aware. A lookup value is compared with a cell through
//! [`Arithmetic::compare`](crate::core::formula::arithmetic::Arithmetic::compare),
//! so `1km` finds a cell holding `1000 m`, and text matches ignore case. A
//! cell of another type or dimension never matches; it is not an error.
//! A found cell is returned with its own unit; a blank one is 0, as in Excel.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::address::column_to_number;
use crate::core::formula::ast::Expr;
use crate::core::formula::context::{CellContent, Grid};
use crate::core::formula::value::{EvalError, EvalResult};
use std::cmp::Ordering;

const FOUND_CELL: &str =
    "Unit of the cell that is returned. The lookup value is matched after unit conversion \
     (1km finds 1000 m); cells of another dimension never match.";
const POSITION: &str = "Dimensionless (a position or a count).";

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, arity, signature, summary, units| FunctionSpec {
        name,
        aliases: &[],
        arity,
        category: Category::Lookup,
        signature,
        summary,
        units,
        excel: ExcelExport::Native,
    };

    registry.builtin(
        spec(
            "VLOOKUP",
            Arity::Between(3, 4),
            "VLOOKUP(lookup_value, table, col_index, [range_lookup])",
            "Finds a value in the first column of a table and returns the cell in the same row \
             of another column. range_lookup is TRUE by default (the largest value not above \
             lookup_value, in a sorted column); FALSE asks for an exact match, where text may \
             use the wildcards * and ?.",
            FOUND_CELL,
        ),
        |scope, args| table_lookup(scope, args, true),
    );
    registry.builtin(
        spec(
            "HLOOKUP",
            Arity::Between(3, 4),
            "HLOOKUP(lookup_value, table, row_index, [range_lookup])",
            "Finds a value in the first row of a table and returns the cell in the same column \
             of another row. range_lookup is TRUE by default (the largest value not above \
             lookup_value, in a sorted row); FALSE asks for an exact match, where text may \
             use the wildcards * and ?.",
            FOUND_CELL,
        ),
        |scope, args| table_lookup(scope, args, false),
    );
    registry.builtin(
        spec(
            "XLOOKUP",
            Arity::Between(3, 6),
            "XLOOKUP(lookup_value, lookup_range, return_range, [if_not_found], [match_mode], [search_mode])",
            "Finds a value in one row or column and returns the cell at the same position of \
             another. match_mode: 0 exact (default), -1 exact or next smaller, 1 exact or next \
             larger, 2 wildcard. search_mode: 1 first to last (default), -1 last to first.",
            "Unit of the cell that is returned, or of if_not_found. The lookup value is matched \
             after unit conversion (1km finds 1000 m); cells of another dimension never match.",
        ),
        xlookup,
    );
    registry.builtin(
        spec(
            "MATCH",
            Arity::Between(2, 3),
            "MATCH(lookup_value, range, [match_type])",
            "Position of a value in one row or column. match_type: 1 (default) the largest \
             value not above lookup_value in ascending data, 0 an exact match (text may use \
             the wildcards * and ?), -1 the smallest value not below it in descending data.",
            "Dimensionless (a position). The lookup value is matched after unit conversion; \
             cells of another dimension never match.",
        ),
        match_fn,
    );
    registry.builtin(
        spec(
            "INDEX",
            Arity::Between(2, 3),
            "INDEX(range, row_num, [col_num])",
            "The cell at a row and column of a range, counted from 1. For a single row or \
             column one index is enough and runs along it.",
            "Unit of the cell that is returned; the indexes must be dimensionless.",
        ),
        index,
    );
    registry.builtin(
        spec(
            "CHOOSE",
            Arity::AtLeast(2),
            "CHOOSE(index, value1, [value2], ...)",
            "Returns the value at a position in the argument list, counted from 1; only that \
             value is evaluated.",
            "Unit of the value that is returned; the index must be dimensionless.",
        ),
        choose,
    );
    registry.builtin(
        spec(
            "ROWS",
            Arity::Exact(1),
            "ROWS(range)",
            "Number of rows in a range.",
            POSITION,
        ),
        |scope, args| Ok(EvalResult::scalar(shape(scope, &args[0])?.height as f64)),
    );
    registry.builtin(
        spec(
            "COLUMNS",
            Arity::Exact(1),
            "COLUMNS(range)",
            "Number of columns in a range.",
            POSITION,
        ),
        |scope, args| Ok(EvalResult::scalar(shape(scope, &args[0])?.width as f64)),
    );
    registry.builtin(
        spec(
            "ROW",
            Arity::Between(0, 1),
            "ROW(reference)",
            "Row number of a cell reference (of the top-left cell for a range). The reference \
             is required: the form without arguments is not supported.",
            POSITION,
        ),
        |scope, args| {
            Ok(EvalResult::scalar(
                required_reference(scope, args)?.row as f64,
            ))
        },
    );
    registry.builtin(
        spec(
            "COLUMN",
            Arity::Between(0, 1),
            "COLUMN(reference)",
            "Column number of a cell reference (of the top-left cell for a range; A is 1). The \
             reference is required: the form without arguments is not supported.",
            POSITION,
        ),
        |scope, args| {
            Ok(EvalResult::scalar(
                required_reference(scope, args)?.col as f64,
            ))
        },
    );
}

// ---------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------

/// How a lookup value is matched against candidate cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatchMode {
    /// Equal after unit conversion; text ignoring case.
    Exact,
    /// As `Exact`, but a text lookup value is a `*` / `?` pattern.
    Wildcard,
    /// Sorted ascending: the last cell that is not above the lookup value.
    SortedAscending,
    /// Sorted descending: the last cell that is not below the lookup value.
    SortedDescending,
    /// Any order: an exact match, else the largest cell below the value.
    NextSmaller,
    /// Any order: an exact match, else the smallest cell above the value.
    NextLarger,
}

/// How a cell orders against the lookup value (`Less`: the cell is smaller).
/// `None` when they cannot be compared: a blank or failed cell, a different
/// type, or a different dimension. A boolean is only ever compared with a
/// boolean, as Excel's lookups do: `TRUE` does not find a 1.
fn cell_ordering(
    scope: &CallScope<'_>,
    lookup: &EvalResult,
    cell: &CellContent,
) -> Option<Ordering> {
    let value = cell.as_value()?;
    if lookup.is_boolean() != value.is_boolean() {
        return None;
    }
    scope
        .arithmetic()
        .compare(lookup, &value)
        .ok()
        .flatten()
        .map(Ordering::reverse)
}

/// The cells of one row or column of a lookup, kept sparse: `len`
/// positions, of which only `entries` (position, content), in order, hold
/// anything. A blank cell never matches a lookup value in any mode, so a
/// search only visits the entries, whatever the length.
struct Line<'g> {
    len: usize,
    entries: Vec<(usize, &'g CellContent)>,
}

/// 0-based position of the cell that matches `lookup`, searching first to
/// last, or last to first when `reverse` is set.
fn find(
    scope: &CallScope<'_>,
    lookup: &EvalResult,
    line: &Line<'_>,
    mode: MatchMode,
    reverse: bool,
) -> Option<usize> {
    let entries = &line.entries;
    let mut order: Box<dyn Iterator<Item = &(usize, &CellContent)>> = if reverse {
        Box::new(entries.iter().rev())
    } else {
        Box::new(entries.iter())
    };
    let ordering = |cell: &CellContent| cell_ordering(scope, lookup, cell);

    match mode {
        MatchMode::Exact => order
            .find(|(_, cell)| ordering(cell) == Some(Ordering::Equal))
            .map(|(i, _)| *i),
        MatchMode::Wildcard => match lookup.as_text().map(Pattern::parse) {
            Some(pattern) => order
                .find(|(_, cell)| match cell {
                    CellContent::Text(text) => pattern.matches(text),
                    _ => false,
                })
                .map(|(i, _)| *i),
            None => order
                .find(|(_, cell)| ordering(cell) == Some(Ordering::Equal))
                .map(|(i, _)| *i),
        },
        MatchMode::SortedAscending => entries
            .iter()
            .rev()
            .find(|(_, cell)| matches!(ordering(cell), Some(Ordering::Less | Ordering::Equal)))
            .map(|(i, _)| *i),
        MatchMode::SortedDescending => entries
            .iter()
            .rev()
            .find(|(_, cell)| matches!(ordering(cell), Some(Ordering::Greater | Ordering::Equal)))
            .map(|(i, _)| *i),
        MatchMode::NextSmaller | MatchMode::NextLarger => {
            let (wanted, better) = if mode == MatchMode::NextSmaller {
                (Ordering::Less, Ordering::Greater)
            } else {
                (Ordering::Greater, Ordering::Less)
            };
            let mut best: Option<(usize, EvalResult)> = None;
            for &(i, cell) in order {
                match ordering(cell) {
                    Some(Ordering::Equal) => return Some(i),
                    Some(side) if side == wanted => {
                        let Some(candidate) = cell.as_value() else {
                            continue;
                        };
                        // Closer to the lookup value than the best so far?
                        let closer = match &best {
                            None => true,
                            Some((_, current)) => {
                                scope
                                    .arithmetic()
                                    .compare(&candidate, current)
                                    .ok()
                                    .flatten()
                                    == Some(better)
                            }
                        };
                        if closer {
                            best = Some((i, candidate));
                        }
                    }
                    _ => {}
                }
            }
            best.map(|(i, _)| i)
        }
    }
}

/// An Excel wildcard pattern: `*` is any run of characters, `?` any single
/// character, and `~` makes the next character literal. Case is ignored.
struct Pattern(Vec<Token>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    AnyRun,
    AnyOne,
    Literal(char),
}

impl Pattern {
    fn parse(pattern: &str) -> Self {
        let mut tokens = Vec::new();
        let mut chars = pattern.chars().flat_map(char::to_lowercase).peekable();
        while let Some(ch) = chars.next() {
            tokens.push(match ch {
                '*' => Token::AnyRun,
                '?' => Token::AnyOne,
                '~' if matches!(chars.peek(), Some('*' | '?' | '~')) => {
                    Token::Literal(chars.next().unwrap_or('~'))
                }
                other => Token::Literal(other),
            });
        }
        Self(tokens)
    }

    fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
        let tokens = &self.0;
        let (mut t, mut p) = (0, 0);
        // Where to resume after the last `*`: (token after it, text position).
        let mut resume: Option<(usize, usize)> = None;
        while t < text.len() {
            match tokens.get(p) {
                Some(Token::AnyRun) => {
                    resume = Some((p + 1, t));
                    p += 1;
                }
                Some(Token::AnyOne) => {
                    t += 1;
                    p += 1;
                }
                Some(Token::Literal(ch)) if *ch == text[t] => {
                    t += 1;
                    p += 1;
                }
                _ => match resume {
                    // Let the last `*` swallow one more character.
                    Some((after_star, at)) => {
                        resume = Some((after_star, at + 1));
                        p = after_star;
                        t = at + 1;
                    }
                    None => return false,
                },
            }
        }
        tokens[p..].iter().all(|token| *token == Token::AnyRun)
    }
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

/// The value to look for. A blank cell holds nothing to find.
fn lookup_value(scope: &CallScope<'_>, expr: &Expr) -> Result<EvalResult, EvalError> {
    if scope.is_blank(expr)? {
        return Err(not_found(scope, "the lookup value is blank"));
    }
    scope.eval(expr)
}

fn not_found(scope: &CallScope<'_>, why: &str) -> EvalError {
    EvalError::NotAvailable(format!("{}: {}", scope.name(), why))
}

fn no_match(scope: &CallScope<'_>, lookup: &EvalResult) -> EvalError {
    not_found(scope, &format!("no match for {}", lookup.to_display_text()))
}

/// A dimensionless number truncated to an integer, as Excel does for
/// positions and mode arguments.
fn whole(scope: &CallScope<'_>, expr: &Expr, what: &str) -> Result<i64, EvalError> {
    let value = scope.dimensionless(expr, what)?;
    if !value.is_finite() {
        return Err(EvalError::InvalidOperation(format!(
            "{} must be a finite number",
            what
        )));
    }
    Ok(value.trunc() as i64)
}

/// A 1-based position turned into a 0-based offset below `len`.
fn offset(
    scope: &CallScope<'_>,
    position: i64,
    len: usize,
    what: &str,
) -> Result<usize, EvalError> {
    usize::try_from(position)
        .ok()
        .filter(|p| (1..=len).contains(p))
        .map(|p| p - 1)
        .ok_or_else(|| {
            EvalError::InvalidOperation(format!(
                "{}: {} {} is out of range (1 to {})",
                scope.name(),
                what,
                position,
                len
            ))
        })
}

/// The value a lookup returns for the cell it found.
fn cell_value(scope: &CallScope<'_>, cell: Option<&CellContent>) -> Result<EvalResult, EvalError> {
    match cell {
        // The found cell's own error, with its kind (`#N/A` stays `#N/A`).
        Some(CellContent::Error(message)) => Err(match EvalError::from_cell_error(message) {
            EvalError::InvalidOperation(_) => EvalError::InvalidOperation(format!(
                "{}: the cell found has error: {}",
                scope.name(),
                message
            )),
            same_kind => same_kind,
        }),
        Some(cell) => Ok(cell.as_value().unwrap_or_else(|| EvalResult::scalar(0.0))),
        None => Err(EvalError::InvalidOperation(format!(
            "{}: position is outside the range",
            scope.name()
        ))),
    }
}

/// A grid that must be one row or one column, as a sparse line of cells.
fn vector<'g>(scope: &CallScope<'_>, grid: &'g Grid, what: &str) -> Result<Line<'g>, EvalError> {
    if grid.width() != 1 && grid.height() != 1 {
        return Err(EvalError::InvalidOperation(format!(
            "{}: {} must be a single row or a single column",
            scope.name(),
            what
        )));
    }
    // In a single row or column, the row-major position is the position
    // along the line.
    Ok(Line {
        len: grid.len(),
        entries: grid.entries().collect(),
    })
}

// ---------------------------------------------------------------------------
// Functions
// ---------------------------------------------------------------------------

/// `VLOOKUP` (`vertical`) and `HLOOKUP`.
fn table_lookup(
    scope: &CallScope<'_>,
    args: &[Expr],
    vertical: bool,
) -> Result<EvalResult, EvalError> {
    let lookup = lookup_value(scope, &args[0])?;
    let table = scope.grid(&args[1])?;
    let (index_name, lines) = if vertical {
        ("col_index", table.width())
    } else {
        ("row_index", table.height())
    };
    let line = offset(
        scope,
        whole(scope, &args[2], index_name)?,
        lines,
        index_name,
    )?;
    let approximate = match args.get(3) {
        Some(arg) => scope.eval(arg)?.is_truthy(scope.name())?,
        None => true,
    };
    let mode = if approximate {
        MatchMode::SortedAscending
    } else {
        MatchMode::Wildcard
    };

    let keys = if vertical {
        Line {
            len: table.height(),
            entries: table.column_entries(0),
        }
    } else {
        Line {
            len: table.width(),
            entries: table.row_entries(0),
        }
    };
    let found = find(scope, &lookup, &keys, mode, false).ok_or_else(|| no_match(scope, &lookup))?;
    let cell = if vertical {
        table.get(found, line)
    } else {
        table.get(line, found)
    };
    cell_value(scope, cell)
}

fn xlookup(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let lookup = lookup_value(scope, &args[0])?;
    let lookup_grid = scope.grid(&args[1])?;
    let return_grid = scope.grid(&args[2])?;
    let keys = vector(scope, &lookup_grid, "lookup_range")?;
    let results = vector(scope, &return_grid, "return_range")?;
    if keys.len != results.len {
        return Err(EvalError::InvalidOperation(format!(
            "XLOOKUP: lookup_range has {} cells but return_range has {}",
            keys.len, results.len
        )));
    }

    let mode = match args.get(4).map(|arg| whole(scope, arg, "match_mode")) {
        None | Some(Ok(0)) => MatchMode::Exact,
        Some(Ok(-1)) => MatchMode::NextSmaller,
        Some(Ok(1)) => MatchMode::NextLarger,
        Some(Ok(2)) => MatchMode::Wildcard,
        Some(Ok(other)) => {
            return Err(EvalError::InvalidOperation(format!(
                "XLOOKUP: match_mode must be 0, -1, 1 or 2, got {}",
                other
            )))
        }
        Some(Err(error)) => return Err(error),
    };
    // The binary search modes (2, -2) give the same answer on sorted data
    // as a linear search in the same direction.
    let reverse = match args.get(5).map(|arg| whole(scope, arg, "search_mode")) {
        None | Some(Ok(1 | 2)) => false,
        Some(Ok(-1 | -2)) => true,
        Some(Ok(other)) => {
            return Err(EvalError::InvalidOperation(format!(
                "XLOOKUP: search_mode must be 1, -1, 2 or -2, got {}",
                other
            )))
        }
        Some(Err(error)) => return Err(error),
    };

    match find(scope, &lookup, &keys, mode, reverse) {
        Some(found) => cell_value(scope, return_grid.at(found)),
        None => match args.get(3) {
            Some(if_not_found) => scope.eval(if_not_found),
            None => Err(no_match(scope, &lookup)),
        },
    }
}

fn match_fn(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let lookup = lookup_value(scope, &args[0])?;
    let grid = scope.grid(&args[1])?;
    let cells = vector(scope, &grid, "range")?;
    let mode = match args.get(2) {
        None => MatchMode::SortedAscending,
        Some(arg) => match scope.dimensionless(arg, "match_type")? {
            t if t > 0.0 => MatchMode::SortedAscending,
            t if t < 0.0 => MatchMode::SortedDescending,
            _ => MatchMode::Wildcard,
        },
    };
    find(scope, &lookup, &cells, mode, false)
        .map(|found| EvalResult::scalar((found + 1) as f64))
        .ok_or_else(|| no_match(scope, &lookup))
}

fn index(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let grid = scope.grid(&args[0])?;
    let first = whole(scope, &args[1], "row_num")?;
    let (row, col) =
        match args.get(2) {
            Some(arg) => (
                offset(scope, first, grid.height(), "row_num")?,
                offset(
                    scope,
                    whole(scope, arg, "col_num")?,
                    grid.width(),
                    "col_num",
                )?,
            ),
            // One index runs along a single row, or down a single column.
            None if grid.height() == 1 => (0, offset(scope, first, grid.width(), "index")?),
            None if grid.width() == 1 => (offset(scope, first, grid.height(), "row_num")?, 0),
            None => return Err(EvalError::InvalidOperation(
                "INDEX needs both row_num and col_num for a range with several rows and columns"
                    .to_string(),
            )),
        };
    cell_value(scope, grid.get(row, col))
}

fn choose(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let choices = &args[1..];
    let chosen = offset(
        scope,
        whole(scope, &args[0], "index")?,
        choices.len(),
        "index",
    )?;
    scope.eval(&choices[chosen])
}

/// Where a reference argument sits on the sheet.
struct Rect {
    /// 1-based column of the top-left cell.
    col: usize,
    /// 1-based row of the top-left cell.
    row: usize,
    width: usize,
    height: usize,
}

/// The rectangle an argument refers to, read from its shape in the formula
/// (the cells are not evaluated). `None` when it is not a reference.
fn reference(expr: &Expr) -> Result<Option<Rect>, EvalError> {
    let corner = |e: &Expr| match e {
        Expr::CellRef { col, row } => column_to_number(col)
            .map(|col| (col, *row))
            .map_err(|e| EvalError::InvalidOperation(e.to_string())),
        _ => Err(EvalError::InvalidOperation(
            "Range must use cell references".to_string(),
        )),
    };
    match expr {
        Expr::CellRef { .. } => {
            let (col, row) = corner(expr)?;
            Ok(Some(Rect {
                col,
                row,
                width: 1,
                height: 1,
            }))
        }
        Expr::Range { start, end } => {
            let (start_col, start_row) = corner(start)?;
            let (end_col, end_row) = corner(end)?;
            Ok(Some(Rect {
                col: start_col.min(end_col),
                row: start_row.min(end_row),
                width: start_col.abs_diff(end_col) + 1,
                height: start_row.abs_diff(end_row) + 1,
            }))
        }
        // The shape of `Sheet2!A1:B3` is that of `A1:B3`.
        Expr::SheetRef {
            reference: inner, ..
        } => reference(inner),
        _ => Ok(None),
    }
}

/// `ROWS` / `COLUMNS`: the shape of a reference; any other value is 1 x 1.
fn shape(scope: &CallScope<'_>, expr: &Expr) -> Result<Rect, EvalError> {
    if let Some(rect) = reference(expr)? {
        return Ok(rect);
    }
    scope.eval(expr)?;
    Ok(Rect {
        col: 1,
        row: 1,
        width: 1,
        height: 1,
    })
}

/// `ROW` / `COLUMN`: the argument must be written as a reference.
fn required_reference(scope: &CallScope<'_>, args: &[Expr]) -> Result<Rect, EvalError> {
    let Some(arg) = args.first() else {
        return Err(EvalError::InvalidOperation(format!(
            "{name} requires a cell reference: {name}() without arguments is not supported",
            name = scope.name()
        )));
    };
    reference(arg)?.ok_or_else(|| {
        EvalError::InvalidOperation(format!(
            "{} requires a cell reference or a range",
            scope.name()
        ))
    })
}
