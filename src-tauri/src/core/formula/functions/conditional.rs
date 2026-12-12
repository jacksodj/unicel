//! Conditional aggregates: SUMIF, COUNTIF, AVERAGEIF and their multi-criteria forms.
//!
//! Every function here selects cells with the same [`Criterion`] matcher.
//!
//! # Criteria
//! - A criterion is a value (`5`, `5m`, a cell) or text. Text may start with
//!   `=`, `<>`, `>`, `>=`, `<` or `<=`; without an operator it means equality.
//! - Text comparands match case-insensitively and may use the wildcards `*`
//!   (any run of characters) and `?` (one character); `~` escapes them.
//! - A comparand with a unit (`5m`, `">5m"`, `"<=2 km"`) is compared
//!   unit-aware: a cell holding 600 cm matches `">5m"`, and a cell of another
//!   dimension is not equal to it and has no order against it.
//! - A bare number (`">5"`) is compared with the cell's stored number,
//!   whatever its unit, as Excel would.
//! - `<>` is the exact complement of `=`, so it also selects blank cells,
//!   text cells and cells of another dimension, as in Excel.
//! - An empty comparand (`""`, `"="`) selects blank cells and empty text;
//!   `"<>"` selects everything else.
//! - `TRUE`, `FALSE` and the texts `"TRUE"`, `"FALSE"` (any case, with an
//!   optional operator) match boolean cells only, as in Excel: a cell
//!   holding 1 does not match `TRUE`. Booleans are never summed or
//!   averaged.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::arithmetic::Arithmetic;
use crate::core::formula::ast::Expr;
use crate::core::formula::context::CellContent;
use crate::core::formula::value::{EvalError, EvalResult, EvalValue};
use crate::core::units::{parse_unit, BaseDimension, Unit, UnitLibrary};
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub(super) fn register(registry: &mut FunctionRegistry) {
    registry.builtin(
        FunctionSpec {
            name: "SUMIF",
            aliases: &[],
            arity: Arity::Between(2, 3),
            category: Category::Aggregate,
            signature: "SUMIF(range, criteria, [sum_range])",
            summary: "Adds the cells that meet a criterion.",
            units: "Unit of the first matching value; the others are converted to it. \
                    A criterion with a unit (5m, \">5m\") compares unit-aware; a bare number \
                    compares the stored numbers. Unlike Excel, sum_range must have the shape of range.",
            excel: ExcelExport::Native,
        },
        sumif,
    );
    registry.builtin(
        FunctionSpec {
            name: "SUMIFS",
            aliases: &[],
            arity: Arity::AtLeast(3),
            category: Category::Aggregate,
            signature:
                "SUMIFS(sum_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)",
            summary: "Adds the cells that meet every criterion.",
            units: "Unit of the first matching value; the others are converted to it. \
                    A criterion with a unit (5m, \">5m\") compares unit-aware; a bare number \
                    compares the stored numbers.",
            excel: ExcelExport::Native,
        },
        sumifs,
    );
    registry.builtin(
        FunctionSpec {
            name: "COUNTIF",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Aggregate,
            signature: "COUNTIF(range, criteria)",
            summary: "Counts the cells that meet a criterion.",
            units: "Dimensionless. A criterion with a unit (5m, \">5m\") compares unit-aware; \
                    a bare number compares the stored numbers.",
            excel: ExcelExport::Native,
        },
        countif,
    );
    registry.builtin(
        FunctionSpec {
            name: "COUNTIFS",
            aliases: &[],
            arity: Arity::AtLeast(2),
            category: Category::Aggregate,
            signature: "COUNTIFS(criteria_range1, criteria1, [criteria_range2, criteria2], ...)",
            summary: "Counts the cells that meet every criterion.",
            units: "Dimensionless. A criterion with a unit (5m, \">5m\") compares unit-aware; \
                    a bare number compares the stored numbers.",
            excel: ExcelExport::Native,
        },
        countifs,
    );
    registry.builtin(
        FunctionSpec {
            name: "AVERAGEIF",
            aliases: &[],
            arity: Arity::Between(2, 3),
            category: Category::Aggregate,
            signature: "AVERAGEIF(range, criteria, [average_range])",
            summary: "Arithmetic mean of the cells that meet a criterion.",
            units: "Unit of the first matching value; the others are converted to it. \
                    A criterion with a unit (5m, \">5m\") compares unit-aware; a bare number \
                    compares the stored numbers. Unlike Excel, average_range must have the shape of range.",
            excel: ExcelExport::Native,
        },
        averageif,
    );
    registry.builtin(
        FunctionSpec {
            name: "AVERAGEIFS",
            aliases: &[],
            arity: Arity::AtLeast(3),
            category: Category::Aggregate,
            signature: "AVERAGEIFS(average_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)",
            summary: "Arithmetic mean of the cells that meet every criterion.",
            units: "Unit of the first matching value; the others are converted to it. \
                    A criterion with a unit (5m, \">5m\") compares unit-aware; a bare number \
                    compares the stored numbers.",
            excel: ExcelExport::Native,
        },
        averageifs,
    );
    registry.builtin(
        FunctionSpec {
            name: "MAXIFS",
            aliases: &[],
            arity: Arity::AtLeast(3),
            category: Category::Aggregate,
            signature:
                "MAXIFS(max_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)",
            summary: "Largest of the cells that meet every criterion; 0 when none does.",
            units: "Unit of the first matching value; the others are converted to it. \
                    A criterion with a unit (5m, \">5m\") compares unit-aware; a bare number \
                    compares the stored numbers.",
            excel: ExcelExport::Native,
        },
        maxifs,
    );
    registry.builtin(
        FunctionSpec {
            name: "MINIFS",
            aliases: &[],
            arity: Arity::AtLeast(3),
            category: Category::Aggregate,
            signature:
                "MINIFS(min_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)",
            summary: "Smallest of the cells that meet every criterion; 0 when none does.",
            units: "Unit of the first matching value; the others are converted to it. \
                    A criterion with a unit (5m, \">5m\") compares unit-aware; a bare number \
                    compares the stored numbers.",
            excel: ExcelExport::Native,
        },
        minifs,
    );
}

/// Comparison operator of a criterion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    Equal,
    NotEqual,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
}

impl Operator {
    /// Split a leading operator off criterion text. No operator means equality.
    fn split(text: &str) -> (Operator, &str) {
        // Two-character operators first, so "<=" is not read as "<" then "=".
        const PREFIXES: [(&str, Operator); 6] = [
            ("<>", Operator::NotEqual),
            ("<=", Operator::LessOrEqual),
            (">=", Operator::GreaterOrEqual),
            ("<", Operator::Less),
            (">", Operator::Greater),
            ("=", Operator::Equal),
        ];
        PREFIXES
            .iter()
            .find_map(|(prefix, operator)| Some((*operator, text.strip_prefix(prefix)?)))
            .unwrap_or((Operator::Equal, text))
    }

    /// Whether an ordering of cell against comparand satisfies the operator.
    fn accepts(self, ordering: Ordering) -> bool {
        match self {
            Operator::Equal => ordering == Ordering::Equal,
            Operator::NotEqual => ordering != Ordering::Equal,
            Operator::Greater => ordering == Ordering::Greater,
            Operator::GreaterOrEqual => ordering != Ordering::Less,
            Operator::Less => ordering == Ordering::Less,
            Operator::LessOrEqual => ordering != Ordering::Greater,
        }
    }
}

/// What a criterion compares cells with.
#[derive(Debug, Clone, PartialEq)]
enum Comparand {
    /// Nothing: selects blank cells and empty text.
    Blank,
    /// A bare number, compared with the cell's stored number.
    Number(f64),
    /// A number with a unit, compared unit-aware.
    Quantity(EvalResult),
    /// Lower-cased text; a wildcard pattern under `=` and `<>`.
    Text(String),
    /// `TRUE` or `FALSE` (a boolean, or the text `"TRUE"`/`"FALSE"`, as
    /// Excel reads criteria): matches boolean cells only.
    Boolean(bool),
}

/// One parsed criterion: an operator and what to compare with.
#[derive(Debug, Clone, PartialEq)]
struct Criterion {
    operator: Operator,
    comparand: Comparand,
}

impl Criterion {
    /// Read a criterion from a function argument.
    fn from_arg(scope: &CallScope<'_>, expr: &Expr) -> Result<Self, EvalError> {
        // Excel reads a reference to a blank cell as the number 0.
        if scope.is_blank(expr)? {
            return Ok(Self::equal_to(Comparand::Number(0.0)));
        }
        let value = scope.eval(expr)?;
        Ok(match value.value {
            EvalValue::Number(number) if value.unit.is_dimensionless() => {
                Self::equal_to(Comparand::Number(number))
            }
            EvalValue::Number(_) => Self::equal_to(Comparand::Quantity(value)),
            EvalValue::Text(ref text) => Self::from_text(text, scope.library()),
            EvalValue::Boolean(b) => Self::equal_to(Comparand::Boolean(b)),
        })
    }

    fn equal_to(comparand: Comparand) -> Self {
        Self {
            operator: Operator::Equal,
            comparand,
        }
    }

    /// Parse criterion text such as `">5m"`, `"<>done"` or `"a*"`.
    fn from_text(text: &str, library: &UnitLibrary) -> Self {
        let (operator, rest) = Operator::split(text);
        let comparand = if rest.trim().is_empty() {
            Comparand::Blank
        } else if rest.trim().eq_ignore_ascii_case("TRUE") {
            Comparand::Boolean(true)
        } else if rest.trim().eq_ignore_ascii_case("FALSE") {
            Comparand::Boolean(false)
        } else {
            parse_quantity(rest, library).unwrap_or_else(|| Comparand::Text(rest.to_lowercase()))
        };
        Self {
            operator,
            comparand,
        }
    }

    /// Whether a cell meets the criterion.
    fn matches(&self, cell: &CellContent, arithmetic: Arithmetic<'_>) -> bool {
        match self.operator {
            Operator::NotEqual => !self.holds(Operator::Equal, cell, arithmetic),
            operator => self.holds(operator, cell, arithmetic),
        }
    }

    fn holds(&self, operator: Operator, cell: &CellContent, arithmetic: Arithmetic<'_>) -> bool {
        let ordering = match (&self.comparand, cell) {
            (Comparand::Blank, cell) => {
                let empty = match cell {
                    CellContent::Text(text) => text.is_empty(),
                    other => other.is_blank(),
                };
                return operator == Operator::Equal && empty;
            }
            (Comparand::Number(number), CellContent::Number(value, _)) => value.partial_cmp(number),
            (Comparand::Boolean(wanted), CellContent::Boolean(value)) => Some(value.cmp(wanted)),
            // A cell of another dimension has no order against the comparand.
            (Comparand::Quantity(quantity), CellContent::Number(value, unit)) => arithmetic
                .compare(&EvalResult::new(*value, unit.clone()), quantity)
                .ok()
                .flatten(),
            (Comparand::Text(pattern), CellContent::Text(text)) => {
                let text = text.to_lowercase();
                if operator == Operator::Equal {
                    return wildcard_match(pattern, &text);
                }
                Some(text.as_str().cmp(pattern.as_str()))
            }
            _ => None,
        };
        ordering.is_some_and(|ordering| operator.accepts(ordering))
    }
}

/// Read `5`, `5m`, `2 km`, `$5` or `50%` as a number with an optional unit.
/// Returns `None` when the text is not a number followed by a known unit.
fn parse_quantity(text: &str, library: &UnitLibrary) -> Option<Comparand> {
    let text = text.trim();
    if let Some(amount) = text.strip_prefix('$') {
        let amount: f64 = amount.trim().parse().ok().filter(|n: &f64| n.is_finite())?;
        let unit = parse_unit("$", library).ok()?;
        return Some(Comparand::Quantity(EvalResult::new(amount, unit)));
    }

    // The longest leading run that reads as a number; backing off lets
    // "5EUR" split as 5 and EUR rather than fail on "5E".
    let numeric_end = text
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | 'e' | 'E')))
        .unwrap_or(text.len());
    let (number, end) = (1..=numeric_end).rev().find_map(|end| {
        let number: f64 = text[..end].parse().ok()?;
        number.is_finite().then_some((number, end))
    })?;

    let unit_text = text[end..].trim();
    if unit_text.is_empty() {
        return Some(Comparand::Number(number));
    }
    // "50%" is the value 0.5 with the percent unit, as in a formula literal.
    if unit_text == "%" {
        let percent = Unit::simple("%", BaseDimension::Custom("%".to_string()));
        return Some(Comparand::Quantity(EvalResult::new(
            number / 100.0,
            percent,
        )));
    }
    let unit = parse_unit(unit_text, library).ok()?;
    if unit.is_dimensionless() {
        return None;
    }
    Some(Comparand::Quantity(EvalResult::new(number, unit)))
}

/// One element of an Excel wildcard pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Glob {
    /// `*`: any run of characters, including none.
    Any,
    /// `?`: exactly one character.
    One,
    /// A character that must match itself.
    Literal(char),
}

/// Whether `text` matches the Excel wildcard `pattern` in full. Both are
/// expected in the same letter case.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let mut globs = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        globs.push(match c {
            '*' => Glob::Any,
            '?' => Glob::One,
            // "~*", "~?" and "~~" are the literal characters.
            '~' => match chars.next_if(|next| matches!(next, '*' | '?' | '~')) {
                Some(escaped) => Glob::Literal(escaped),
                None => Glob::Literal('~'),
            },
            other => Glob::Literal(other),
        });
    }

    let text: Vec<char> = text.chars().collect();
    // reachable[i]: the globs consumed so far can match the first i characters.
    let mut reachable = vec![false; text.len() + 1];
    reachable[0] = true;
    for glob in globs {
        let mut next = vec![false; text.len() + 1];
        match glob {
            Glob::Any => {
                let mut seen = false;
                for (i, slot) in next.iter_mut().enumerate() {
                    seen |= reachable[i];
                    *slot = seen;
                }
            }
            Glob::One => {
                next[1..].copy_from_slice(&reachable[..text.len()]);
            }
            Glob::Literal(c) => {
                for i in 0..text.len() {
                    next[i + 1] = reachable[i] && text[i] == c;
                }
            }
        }
        reachable = next;
    }
    reachable[text.len()]
}

/// The cells selected by `(criteria_range, criterion)` argument pairs.
///
/// Kept sparse, so a huge criteria range costs the cells it holds: a
/// position that holds something in some criteria range has its own flag,
/// and every other position is blank in every criteria range, so one flag
/// (`blank`) answers for all of them.
struct Selection {
    width: usize,
    height: usize,
    /// Whether a position blank in every criteria range meets every
    /// criterion.
    blank: bool,
    /// Row-major position to whether it meets every criterion, for the
    /// positions that hold something in at least one criteria range.
    flags: BTreeMap<usize, bool>,
}

impl Selection {
    /// Evaluate the pairs. Every criteria range must have the same shape.
    fn new(scope: &CallScope<'_>, pairs: &[Expr]) -> Result<Self, EvalError> {
        if pairs.is_empty() || !pairs.len().is_multiple_of(2) {
            return Err(EvalError::InvalidOperation(format!(
                "{} requires each criteria range to be followed by its criterion",
                scope.name()
            )));
        }
        let mut selection: Option<Selection> = None;
        for pair in pairs.as_chunks::<2>().0 {
            let grid = scope.grid(&pair[0])?;
            let criterion = Criterion::from_arg(scope, &pair[1])?;
            let matches = |cell: &CellContent| criterion.matches(cell, scope.arithmetic());
            let blank = matches(&CellContent::Missing);
            match &mut selection {
                None => {
                    selection = Some(Selection {
                        width: grid.width(),
                        height: grid.height(),
                        blank,
                        flags: grid
                            .entries()
                            .map(|(index, cell)| (index, matches(cell)))
                            .collect(),
                    });
                }
                Some(selection) => {
                    selection.require_shape(scope, grid.width(), grid.height())?;
                    let cells: BTreeMap<usize, &CellContent> = grid.entries().collect();
                    for (index, flag) in selection.flags.iter_mut() {
                        *flag &= match cells.get(index) {
                            Some(cell) => matches(cell),
                            None => blank,
                        };
                    }
                    for (index, cell) in cells {
                        if !selection.flags.contains_key(&index) {
                            let flag = selection.blank && matches(cell);
                            selection.flags.insert(index, flag);
                        }
                    }
                    selection.blank &= blank;
                }
            }
        }
        selection.ok_or_else(|| {
            EvalError::InvalidOperation(format!("{} requires a criteria range", scope.name()))
        })
    }

    fn require_shape(
        &self,
        scope: &CallScope<'_>,
        width: usize,
        height: usize,
    ) -> Result<(), EvalError> {
        if (width, height) == (self.width, self.height) {
            return Ok(());
        }
        Err(EvalError::InvalidOperation(format!(
            "{} requires ranges of the same shape, got {}x{} and {}x{} (columns x rows)",
            scope.name(),
            self.width,
            self.height,
            width,
            height
        )))
    }

    /// Whether the cell at a row-major position is selected.
    fn selected(&self, index: usize) -> bool {
        self.flags.get(&index).copied().unwrap_or(self.blank)
    }

    /// Number of selected cells, counted without visiting the blanks.
    fn count(&self) -> usize {
        let flagged = self.flags.values().filter(|flag| **flag).count();
        let blanks = if self.blank {
            self.width * self.height - self.flags.len()
        } else {
            0
        };
        flagged + blanks
    }

    /// The numbers in the selected cells of `values`, in the unit of the
    /// first one. With nothing selected, the unit is that of the first
    /// number in `values`, so an empty result still has the range's unit.
    fn numbers(&self, scope: &CallScope<'_>, values: &Expr) -> Result<(Vec<f64>, Unit), EvalError> {
        let grid = scope.grid(values)?;
        self.require_shape(scope, grid.width(), grid.height())?;
        // Only cells that hold something can be numbers.
        let chosen: Vec<EvalResult> = grid
            .entries()
            .filter(|(index, _)| self.selected(*index))
            .filter_map(|(_, cell)| cell.as_number())
            .collect();
        if chosen.is_empty() {
            let unit = grid
                .entries()
                .find_map(|(_, cell)| cell.as_number())
                .map_or_else(Unit::dimensionless, |first| first.unit);
            return Ok((Vec::new(), unit));
        }
        scope.arithmetic().align_all(&chosen, scope.name())
    }
}

/// Numbers selected by `F(range, criteria, [value_range])`.
fn single_criterion(scope: &CallScope<'_>, args: &[Expr]) -> Result<(Vec<f64>, Unit), EvalError> {
    let selection = Selection::new(scope, &args[..2])?;
    selection.numbers(scope, args.get(2).unwrap_or(&args[0]))
}

/// Numbers selected by `F(value_range, criteria_range1, criteria1, ...)`.
fn multiple_criteria(scope: &CallScope<'_>, args: &[Expr]) -> Result<(Vec<f64>, Unit), EvalError> {
    let selection = Selection::new(scope, &args[1..])?;
    selection.numbers(scope, &args[0])
}

fn total(numbers: &[f64], unit: Unit) -> EvalResult {
    EvalResult::new(numbers.iter().sum(), unit)
}

fn mean(numbers: &[f64], unit: Unit) -> Result<EvalResult, EvalError> {
    if numbers.is_empty() {
        return Err(EvalError::DivisionByZero);
    }
    Ok(EvalResult::new(
        numbers.iter().sum::<f64>() / numbers.len() as f64,
        unit,
    ))
}

fn sumif(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = single_criterion(scope, args)?;
    Ok(total(&numbers, unit))
}

fn sumifs(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = multiple_criteria(scope, args)?;
    Ok(total(&numbers, unit))
}

fn countif(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    Ok(EvalResult::scalar(
        Selection::new(scope, args)?.count() as f64
    ))
}

fn countifs(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    countif(scope, args)
}

fn averageif(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = single_criterion(scope, args)?;
    mean(&numbers, unit)
}

fn averageifs(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = multiple_criteria(scope, args)?;
    mean(&numbers, unit)
}

fn maxifs(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = multiple_criteria(scope, args)?;
    let largest = numbers.into_iter().reduce(f64::max).unwrap_or(0.0);
    Ok(EvalResult::new(largest, unit))
}

fn minifs(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = multiple_criteria(scope, args)?;
    let smallest = numbers.into_iter().reduce(f64::min).unwrap_or(0.0);
    Ok(EvalResult::new(smallest, unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_match_whole_text_and_honour_escapes() {
        assert!(wildcard_match("a*", "apple"));
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("a?c", "abc"));
        assert!(!wildcard_match("a?c", "ac"));
        assert!(!wildcard_match("a*", "banana"));
        assert!(wildcard_match("*an*", "banana"));
        assert!(wildcard_match("what~?", "what?"));
        assert!(!wildcard_match("what~?", "whats"));
        assert!(wildcard_match("5~*", "5*"));
        assert!(wildcard_match("a~b", "a~b"));
    }

    #[test]
    fn criterion_text_splits_operator_number_and_unit() {
        let library = UnitLibrary::new();
        let parsed = Criterion::from_text(">=2 km", &library);
        assert_eq!(parsed.operator, Operator::GreaterOrEqual);
        match parsed.comparand {
            Comparand::Quantity(quantity) => {
                assert_eq!(quantity.as_number(), Some(2.0));
                assert_eq!(quantity.unit.canonical(), "km");
            }
            other => panic!("expected a quantity, got {:?}", other),
        }

        assert_eq!(
            Criterion::from_text("<>-1.5e2", &library),
            Criterion {
                operator: Operator::NotEqual,
                comparand: Comparand::Number(-150.0),
            }
        );
        assert_eq!(
            Criterion::from_text("5 Apples", &library).comparand,
            Comparand::Text("5 apples".to_string())
        );
        assert_eq!(
            Criterion::from_text("=", &library).comparand,
            Comparand::Blank
        );
    }
}
