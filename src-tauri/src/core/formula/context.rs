//! The evaluator's view of the outside world.
//!
//! [`EvalContext`] is the only thing the formula engine knows about where
//! cell values come from. The workbook implements it for live evaluation
//! (every sheet, names); a sheet on its own implements it for itself; tests
//! and tools can implement it over a plain map; [`NoContext`] serves formulas
//! that contain literals only.

use super::value::{EvalError, EvalResult, EvalValue, NumberFormat};
use crate::core::address::{CellAddr, CellRange};
use crate::core::units::Unit;

/// What a cell holds, as far as formula evaluation is concerned.
#[derive(Debug, Clone, PartialEq)]
pub enum CellContent {
    /// No cell has ever been stored at the address.
    Missing,
    /// The cell exists but has no value.
    Empty,
    /// A number with its storage unit.
    Number(f64, Unit),
    /// Text.
    Text(String),
    /// A logical value (`TRUE` or `FALSE`).
    Boolean(bool),
    /// The cell's own formula failed; the message says why.
    Error(String),
}

impl CellContent {
    /// The numeric value and unit, when the cell holds a number. A boolean
    /// is not a number here: functions that aggregate a range skip boolean
    /// cells, as Excel's do.
    pub fn as_number(&self) -> Option<EvalResult> {
        match self {
            CellContent::Number(n, unit) => Some(EvalResult::new(*n, unit.clone())),
            _ => None,
        }
    }

    /// Whether the cell holds nothing (missing or empty).
    pub fn is_blank(&self) -> bool {
        matches!(self, CellContent::Missing | CellContent::Empty)
    }

    /// The cell as an evaluated value, when it holds a number, text or a
    /// boolean.
    pub fn as_value(&self) -> Option<EvalResult> {
        match self {
            CellContent::Number(n, unit) => Some(EvalResult::new(*n, unit.clone())),
            CellContent::Text(text) => Some(EvalResult::text(text.clone())),
            CellContent::Boolean(b) => Some(EvalResult::boolean(*b)),
            _ => None,
        }
    }
}

impl From<EvalResult> for CellContent {
    fn from(result: EvalResult) -> Self {
        match result.value {
            EvalValue::Number(n) => CellContent::Number(n, result.unit),
            EvalValue::Text(text) => CellContent::Text(text),
            EvalValue::Boolean(b) => CellContent::Boolean(b),
        }
    }
}

/// What every position of a [`Grid`] that holds nothing reads as.
static MISSING: CellContent = CellContent::Missing;

/// A rectangle of cell contents. Lookup functions work on grids; a single
/// value is a 1 x 1 grid.
///
/// # Representation and cost
/// A grid is sparse: its dimensions plus the positions that hold something
/// (any content other than [`CellContent::Missing`]), in row-major order.
/// Every other position is `Missing`, a blank. `SUM(A1:ZZZ9999)` over a
/// sheet of ten cells is a grid of about 180 million positions holding ten
/// entries, and costs ten entries to build and to read.
///
/// - [`Grid::entries`] visits the occupied positions only, in row-major
///   order: use it wherever blanks contribute nothing, or can be counted
///   arithmetically ([`Grid::len`] minus the entries).
/// - [`Grid::get`] and [`Grid::at`] answer any position (a binary search).
/// - [`Grid::row`] and [`Grid::column`] materialise one line, blanks
///   included: their cost is the line's length. The `_entries` variants
///   cost the grid's entries instead.
///
/// No method materialises the whole rectangle.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    width: usize,
    height: usize,
    /// Occupied positions as `(row * width + col, content)`, sorted by
    /// position, no duplicates, never `Missing`.
    entries: Vec<(usize, CellContent)>,
}

impl Grid {
    /// Build a grid from row-major cells. `cells.len()` must be
    /// `width * height`; otherwise the grid is rejected.
    pub fn new(width: usize, height: usize, cells: Vec<CellContent>) -> Option<Self> {
        (width > 0 && Some(cells.len()) == width.checked_mul(height)).then(|| Self {
            width,
            height,
            entries: cells
                .into_iter()
                .enumerate()
                .filter(|(_, content)| *content != CellContent::Missing)
                .collect(),
        })
    }

    /// Build a grid from the positions that hold something, given as
    /// 0-based `(row, col, content)` in any order. Positions not listed are
    /// `Missing`; listed `Missing` contents are dropped, and when a position
    /// is listed twice the first wins. Rejected when a dimension is zero,
    /// the area does not fit in a `usize`, or a position is outside.
    pub fn sparse(
        width: usize,
        height: usize,
        cells: impl IntoIterator<Item = (usize, usize, CellContent)>,
    ) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        width.checked_mul(height)?;
        let mut entries = Vec::new();
        for (row, col, content) in cells {
            if row >= height || col >= width {
                return None;
            }
            if content != CellContent::Missing {
                entries.push((row * width + col, content));
            }
        }
        // Stable, so the first of two duplicates stays first.
        entries.sort_by_key(|(index, _)| *index);
        entries.dedup_by_key(|(index, _)| *index);
        Some(Self {
            width,
            height,
            entries,
        })
    }

    /// A 1 x 1 grid holding one value.
    pub fn single(content: CellContent) -> Self {
        Self {
            width: 1,
            height: 1,
            entries: if content == CellContent::Missing {
                Vec::new()
            } else {
                vec![(0, content)]
            },
        }
    }

    /// Number of columns.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Number of rows.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Number of positions (`width * height`), blank or not.
    pub fn len(&self) -> usize {
        self.width * self.height
    }

    /// Whether the grid has no positions at all.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Content at a 0-based row and column (`Missing` where nothing is
    /// stored); `None` outside the grid.
    pub fn get(&self, row: usize, col: usize) -> Option<&CellContent> {
        (row < self.height && col < self.width).then(|| self.lookup(row * self.width + col))
    }

    /// Content at a 0-based row-major position (`row * width + col`);
    /// `None` outside the grid.
    pub fn at(&self, index: usize) -> Option<&CellContent> {
        (index < self.len()).then(|| self.lookup(index))
    }

    fn lookup(&self, index: usize) -> &CellContent {
        match self.entries.binary_search_by_key(&index, |(i, _)| *i) {
            Ok(found) => &self.entries[found].1,
            Err(_) => &MISSING,
        }
    }

    /// The occupied positions, row by row: `(row * width + col, content)`.
    /// Every position not visited is `Missing`.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = (usize, &CellContent)> + '_ {
        self.entries
            .iter()
            .map(|(index, content)| (*index, content))
    }

    /// One row, left to right, blanks included (cost: the grid's width).
    pub fn row(&self, row: usize) -> Vec<&CellContent> {
        (0..self.width)
            .filter_map(|col| self.get(row, col))
            .collect()
    }

    /// One column, top to bottom, blanks included (cost: the grid's
    /// height).
    pub fn column(&self, col: usize) -> Vec<&CellContent> {
        (0..self.height)
            .filter_map(|row| self.get(row, col))
            .collect()
    }

    /// The occupied positions of one row, as `(column, content)`, left to
    /// right (cost: the grid's entries).
    pub fn row_entries(&self, row: usize) -> Vec<(usize, &CellContent)> {
        let start = row.saturating_mul(self.width);
        let end = start.saturating_add(self.width);
        self.entries()
            .filter(|(index, _)| (start..end).contains(index))
            .map(|(index, content)| (index - start, content))
            .collect()
    }

    /// The occupied positions of one column, as `(row, content)`, top to
    /// bottom (cost: the grid's entries).
    pub fn column_entries(&self, col: usize) -> Vec<(usize, &CellContent)> {
        if col >= self.width {
            return Vec::new();
        }
        self.entries()
            .filter(|(index, _)| index % self.width == col)
            .map(|(index, content)| (index / self.width, content))
            .collect()
    }
}

/// Source of cell and name values for an evaluation.
///
/// # Contract
/// - `cell` must be pure for the lifetime of one evaluation: asking for the
///   same address twice returns the same content.
/// - `cell` returns stored values. It does not trigger recalculation; the
///   caller is responsible for evaluating cells in dependency order.
/// - `named` returns `Err(EvalError::NamedRefNotFound)` for unknown names.
/// - `sheet_cell` and `sheet_range` answer references qualified by a sheet
///   name (`Sheet2!A1`, `'My Sheet'!A1:B3`); see their documentation. A
///   context that knows only one sheet keeps the defaults, which make every
///   such reference a `#REF!` error.
///
/// The evaluator treats a qualified reference exactly like an unqualified
/// one once the context has answered: the same values, units, blanks and
/// error kinds (D27) reach the formula, and range functions see the same
/// sparse lists.
pub trait EvalContext {
    /// Content of one cell.
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError>;

    /// Value of a named reference.
    fn named(&self, name: &str) -> Result<EvalResult, EvalError>;

    /// How the number in one cell is shown (a date, a time, or General).
    ///
    /// A formula that is a reference to a cell gives that cell's number
    /// with its format, so `=A1` of a date is a date. The default knows no
    /// formats: every cell is General.
    fn cell_format(&self, addr: &CellAddr) -> NumberFormat {
        let _ = addr;
        NumberFormat::General
    }

    /// [`EvalContext::cell_format`] for a cell on the sheet called `sheet`
    /// (found as [`EvalContext::sheet_cell`] finds it; General when there
    /// is no such sheet).
    fn sheet_cell_format(&self, sheet: &str, addr: &CellAddr) -> NumberFormat {
        let _ = (sheet, addr);
        NumberFormat::General
    }

    /// The current local date and time, for `TODAY()` and `NOW()`.
    ///
    /// The default reads the system clock. Tests override it to pin time.
    fn now(&self) -> chrono::NaiveDateTime {
        chrono::Local::now().naive_local()
    }

    /// The cells of a rectangle that hold something, in row-major order.
    ///
    /// # Contract
    /// - Lists the cells inside `range` whose content is not
    ///   [`CellContent::Missing`] (stored cells, `Empty` ones included),
    ///   each with its address, ordered by row and then by column, each
    ///   address at most once. Every address not listed is `Missing`, that
    ///   is blank. (A `Missing` entry may be listed; callers ignore it.)
    /// - The cost should follow the number of cells listed, not the
    ///   rectangle's area: `SUM(A1:ZZZ9999)` over a sheet of ten cells must
    ///   not visit 180 million addresses. A function that needs positions
    ///   builds a sparse [`Grid`] from this list, and counts blanks as the
    ///   area minus the cells listed.
    /// - Pure for the length of one evaluation, like `cell`, and consistent
    ///   with it: a listed cell has the content `cell` returns for it.
    ///
    /// The default cannot know which cells exist, so it asks `cell` for
    /// every address of the rectangle and keeps those that are not
    /// `Missing`: its cost is the area. It suits small map-backed contexts;
    /// a context backed by real storage overrides it (the sheet's does, with
    /// an ordered index).
    fn range(&self, range: &CellRange) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        let mut cells = Vec::new();
        for addr in range.addresses() {
            match self.cell(&addr)? {
                CellContent::Missing => {}
                content => cells.push((addr, content)),
            }
        }
        Ok(cells)
    }

    /// Content of one cell on the sheet called `sheet`.
    ///
    /// # Contract
    /// - `sheet` is the name as written in the formula, without quotes. It
    ///   is matched against the sheet names ignoring case, as Excel does
    ///   (sheet names are unique ignoring case). A name may be the
    ///   formula's own sheet: then the answer is what [`EvalContext::cell`]
    ///   gives.
    /// - A sheet that does not exist is `Err(EvalError::CellNotFound)`
    ///   (`#REF!`): the formula stays as written and works once a sheet of
    ///   that name exists.
    /// - Otherwise the same as [`EvalContext::cell`] on that sheet: stored
    ///   content (`Missing` where nothing is stored), pure for the length of
    ///   one evaluation, never a recalculation. The caller evaluates cells
    ///   in an order that respects references across sheets.
    ///
    /// The default knows no other sheet: every name is `#REF!`.
    fn sheet_cell(&self, sheet: &str, addr: &CellAddr) -> Result<CellContent, EvalError> {
        let _ = addr;
        Err(EvalError::CellNotFound(format!(
            "there is no sheet named '{}'",
            sheet
        )))
    }

    /// The cells of a rectangle on the sheet called `sheet` that hold
    /// something, in row-major order.
    ///
    /// # Contract
    /// The sheet is found as [`EvalContext::sheet_cell`] finds it (a missing
    /// sheet is `Err(EvalError::CellNotFound)`); the list follows the
    /// contract of [`EvalContext::range`] on that sheet, including its cost
    /// rule: a context backed by real storage lists the stored cells without
    /// visiting the rectangle's area, and must stay consistent with
    /// `sheet_cell`.
    ///
    /// The default asks `sheet_cell` for every address of the rectangle (cost:
    /// the area), which suits small map-backed contexts; a missing sheet
    /// fails on the first address.
    fn sheet_range(
        &self,
        sheet: &str,
        range: &CellRange,
    ) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        let mut cells = Vec::new();
        for addr in range.addresses() {
            match self.sheet_cell(sheet, &addr)? {
                CellContent::Missing => {}
                content => cells.push((addr, content)),
            }
        }
        Ok(cells)
    }
}

/// Context for formulas evaluated on their own, with no sheet behind them.
/// Every reference is an error.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoContext;

impl EvalContext for NoContext {
    fn cell(&self, _addr: &CellAddr) -> Result<CellContent, EvalError> {
        Err(EvalError::CellNotFound(
            "Cell references not supported in standalone evaluation".to_string(),
        ))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(format!(
            "Named reference '{}' not supported in standalone evaluation",
            name
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(n: f64) -> CellContent {
        CellContent::Number(n, Unit::dimensionless())
    }

    #[test]
    fn a_sparse_grid_reads_like_the_dense_one() {
        let dense = Grid::new(
            3,
            2,
            vec![
                number(1.0),
                CellContent::Missing,
                CellContent::Empty,
                CellContent::Missing,
                CellContent::Text("x".into()),
                number(2.0),
            ],
        )
        .unwrap();
        let sparse = Grid::sparse(
            3,
            2,
            vec![
                (1, 2, number(2.0)),
                (0, 0, number(1.0)),
                (1, 1, CellContent::Text("x".into())),
                (0, 2, CellContent::Empty),
                (1, 0, CellContent::Missing),
            ],
        )
        .unwrap();
        assert_eq!(dense, sparse);
        assert_eq!(sparse.len(), 6);
        assert_eq!(sparse.get(0, 1), Some(&CellContent::Missing));
        assert_eq!(sparse.get(1, 2), Some(&number(2.0)));
        assert_eq!(sparse.get(2, 0), None);
        assert_eq!(sparse.at(4), Some(&CellContent::Text("x".into())));
        assert_eq!(sparse.at(6), None);
        let order: Vec<usize> = sparse.entries().map(|(i, _)| i).collect();
        assert_eq!(order, [0, 2, 4, 5]);
        assert_eq!(sparse.row(0).len(), 3);
        assert_eq!(sparse.column(2), vec![&CellContent::Empty, &number(2.0)]);
        assert_eq!(
            sparse.row_entries(1),
            vec![(1, &CellContent::Text("x".into())), (2, &number(2.0))]
        );
        assert_eq!(
            sparse.column_entries(0),
            vec![(0, &number(1.0))],
            "the Missing entry was dropped"
        );
    }

    #[test]
    fn a_huge_grid_holds_only_its_entries() {
        let grid = Grid::sparse(18_278, 9_999, vec![(9_000, 18_000, number(5.0))]).unwrap();
        assert_eq!(grid.len(), 18_278 * 9_999);
        assert_eq!(grid.entries().count(), 1);
        assert_eq!(grid.get(9_000, 18_000), Some(&number(5.0)));
        assert_eq!(grid.get(0, 0), Some(&CellContent::Missing));
        assert!(Grid::sparse(2, 2, vec![(2, 0, number(1.0))]).is_none());
        assert!(Grid::sparse(0, 2, Vec::new()).is_none());
        assert!(Grid::sparse(usize::MAX, 2, Vec::new()).is_none());
    }
}
