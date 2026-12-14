//! Cell addressing: A1-style addresses and column letter arithmetic.
//!
//! This is the single home for address parsing and column conversion. The
//! formula engine, the sheet model and the file formats all share it, so a
//! column letter means the same thing everywhere.

use std::fmt;
use thiserror::Error;

/// Error produced when text is not a valid A1-style cell address or column.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("Invalid cell reference: {0}")]
pub struct AddressError(pub String);

/// A cell address (column letters, 1-based row).
///
/// Invariant for addresses built by [`CellAddr::from_string`]: `col` is
/// non-empty upper-case ASCII letters and `row` parsed as a number.
/// [`CellAddr::new`] stores what it is given, so callers that build addresses
/// from user input should prefer `from_string`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellAddr {
    pub col: String,
    pub row: usize,
}

impl CellAddr {
    /// Build an address from a column and a 1-based row.
    pub fn new(col: impl Into<String>, row: usize) -> Self {
        Self {
            col: col.into(),
            row,
        }
    }

    /// Parse an A1-style address such as `B12` (case-insensitive).
    ///
    /// The text must be column letters followed by a row number of 1 or
    /// more, each optionally preceded by `$` (`$B$12`); surrounding spaces
    /// are ignored. Anything else, such as `1A`, `A0` or `Sheet2!A1`, is an
    /// error rather than a guess.
    pub fn parse(s: &str) -> Result<Self, AddressError> {
        let invalid = || AddressError(s.to_string());
        let text = s.trim();
        let text = text.strip_prefix('$').unwrap_or(text);
        let letters = text
            .find(|c: char| !c.is_ascii_alphabetic())
            .ok_or_else(invalid)?;
        let (col, rest) = text.split_at(letters);
        let digits = rest.strip_prefix('$').unwrap_or(rest);
        if col.is_empty() || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid());
        }
        match digits.parse::<usize>() {
            Ok(row) if row >= 1 => Ok(Self {
                col: col.to_ascii_uppercase(),
                row,
            }),
            _ => Err(invalid()),
        }
    }

    /// Parse an A1-style address. Same as [`CellAddr::parse`]; kept because
    /// it is the name existing callers use.
    pub fn from_string(s: &str) -> Result<Self, AddressError> {
        Self::parse(s)
    }

    /// 1-based column number (`A` = 1, `Z` = 26, `AA` = 27).
    pub fn col_number(&self) -> Result<usize, AddressError> {
        column_to_number(&self.col)
    }
}

impl CellAddr {
    /// The address as a 1-based `(row, column number)` pair, when the
    /// column is written in canonical form (upper-case letters only).
    ///
    /// Rectangles are enumerated with canonical letters, so only a
    /// canonical address can be found by one; an address built with
    /// lower-case or other letters (see [`CellAddr::new`]) has no position.
    pub fn position(&self) -> Option<(usize, usize)> {
        if self.col.is_empty() || !self.col.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }
        column_to_number(&self.col).ok().map(|col| (self.row, col))
    }
}

impl fmt::Display for CellAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.col, self.row)
    }
}

/// Convert column letters to a 1-based number (`A` = 1, `Z` = 26, `AA` = 27).
pub fn column_to_number(col: &str) -> Result<usize, AddressError> {
    if col.is_empty() {
        return Err(AddressError("Empty column letter".to_string()));
    }

    let mut result = 0usize;
    for ch in col.chars() {
        if !ch.is_ascii_alphabetic() {
            return Err(AddressError(format!("Invalid column letter: {}", col)));
        }
        let digit = ch.to_ascii_uppercase() as usize - 'A' as usize + 1;
        result = result
            .checked_mul(26)
            .and_then(|r| r.checked_add(digit))
            .ok_or_else(|| AddressError(format!("Column letters too long: {}", col)))?;
    }

    Ok(result)
}

/// Convert a 1-based column number to letters (1 = `A`, 26 = `Z`, 27 = `AA`).
pub fn number_to_column(mut num: usize) -> Result<String, AddressError> {
    if num == 0 {
        return Err(AddressError("Column number must be >= 1".to_string()));
    }

    let mut result = String::new();
    while num > 0 {
        let rem = (num - 1) % 26;
        result.push((b'A' + rem as u8) as char);
        num = (num - 1) / 26;
    }

    Ok(result.chars().rev().collect())
}

/// A rectangular block of cells, normalised so `start` is the top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellRange {
    first_col: usize,
    last_col: usize,
    first_row: usize,
    last_row: usize,
}

impl CellRange {
    /// Build the rectangle spanned by two corner addresses, in either order.
    pub fn new(a: &CellAddr, b: &CellAddr) -> Result<Self, AddressError> {
        let (ca, cb) = (a.col_number()?, b.col_number()?);
        Ok(Self {
            first_col: ca.min(cb),
            last_col: ca.max(cb),
            first_row: a.row.min(b.row),
            last_row: a.row.max(b.row),
        })
    }

    /// 1-based number of the leftmost column.
    pub fn first_col(&self) -> usize {
        self.first_col
    }

    /// 1-based number of the rightmost column.
    pub fn last_col(&self) -> usize {
        self.last_col
    }

    /// 1-based number of the top row.
    pub fn first_row(&self) -> usize {
        self.first_row
    }

    /// 1-based number of the bottom row.
    pub fn last_row(&self) -> usize {
        self.last_row
    }

    /// Whether the cell at a 1-based row and column number lies inside the
    /// rectangle.
    pub fn contains_position(&self, row: usize, col: usize) -> bool {
        (self.first_row..=self.last_row).contains(&row)
            && (self.first_col..=self.last_col).contains(&col)
    }

    /// Number of cells in the rectangle, or `None` when that number does
    /// not fit in a `usize` (rows have no upper limit in the grammar).
    pub fn area(&self) -> Option<usize> {
        self.width().checked_mul(self.height())
    }

    /// Number of columns in the rectangle.
    pub fn width(&self) -> usize {
        self.last_col - self.first_col + 1
    }

    /// Number of rows in the rectangle.
    pub fn height(&self) -> usize {
        self.last_row - self.first_row + 1
    }

    /// Number of cells in the rectangle (saturating at `usize::MAX`; see
    /// [`CellRange::area`] for the checked form).
    pub fn len(&self) -> usize {
        self.width().saturating_mul(self.height())
    }

    /// A range always holds at least one cell.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Whether the address lies inside the rectangle.
    pub fn contains(&self, addr: &CellAddr) -> bool {
        match addr.col_number() {
            Ok(col) => {
                (self.first_col..=self.last_col).contains(&col)
                    && (self.first_row..=self.last_row).contains(&addr.row)
            }
            Err(_) => false,
        }
    }

    /// Every address in the rectangle, row by row (row-major order).
    ///
    /// This visits the whole rectangle, so its cost is the rectangle's area.
    /// To read the cells a sheet actually holds, use
    /// [`EvalContext::range`](crate::core::formula::EvalContext::range) or
    /// `Sheet::get_range`, which cost what the rectangle contains.
    pub fn addresses(&self) -> impl Iterator<Item = CellAddr> + '_ {
        (self.first_row..=self.last_row).flat_map(move |row| {
            (self.first_col..=self.last_col).map(move |col| {
                // `col` is >= 1 because it came from `column_to_number`.
                CellAddr::new(number_to_column(col).unwrap_or_default(), row)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_displays_addresses() {
        let addr = CellAddr::parse("b12").unwrap();
        assert_eq!(addr, CellAddr::new("B", 12));
        assert_eq!(addr.to_string(), "B12");
        assert!(CellAddr::parse("12").is_err());
        assert!(CellAddr::parse("B").is_err());
    }

    #[test]
    fn column_letters_round_trip() {
        for n in [1, 2, 26, 27, 52, 53, 702, 703, 16384] {
            let letters = number_to_column(n).unwrap();
            assert_eq!(column_to_number(&letters).unwrap(), n);
        }
        assert_eq!(number_to_column(27).unwrap(), "AA");
        assert!(number_to_column(0).is_err());
        assert!(column_to_number("A1").is_err());
    }

    #[test]
    fn range_is_normalised_and_row_major() {
        let range = CellRange::new(&CellAddr::new("B", 3), &CellAddr::new("A", 2)).unwrap();
        assert_eq!(range.width(), 2);
        assert_eq!(range.height(), 2);
        let cells: Vec<String> = range.addresses().map(|a| a.to_string()).collect();
        assert_eq!(cells, ["A2", "B2", "A3", "B3"]);
        assert!(range.contains(&CellAddr::new("B", 2)));
        assert!(!range.contains(&CellAddr::new("C", 2)));
    }

    #[test]
    fn parse_accepts_only_well_formed_addresses() {
        for (text, col, row) in [
            ("B12", "B", 12),
            ("aa7", "AA", 7),
            ("$C$3", "C", 3),
            (" D4 ", "D", 4),
        ] {
            let addr = CellAddr::parse(text).unwrap();
            assert_eq!((addr.col.as_str(), addr.row), (col, row), "{text}");
        }
        for text in [
            "",
            "A",
            "12",
            "1A",
            "A0",
            "A1B2",
            "Sheet2!A1",
            "A-1",
            "A1:B2",
            "A 1",
            "$",
            "A$",
        ] {
            assert!(
                CellAddr::parse(text).is_err(),
                "{text:?} should be rejected"
            );
        }
    }
}
