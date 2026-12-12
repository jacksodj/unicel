// Abstract Syntax Tree for formulas

use serde::{Deserialize, Serialize};

/// A parsed formula expression
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expr {
    /// A numeric literal (e.g., 42, 3.14)
    Number(f64),

    /// A number with a unit literal (e.g., 100m, 5.5kg)
    NumberWithUnit {
        value: f64,
        unit: String,
    },

    /// A string literal (e.g., "Hello", "world")
    String(String),

    /// A cell reference (e.g., A1, B12)
    CellRef {
        col: String,
        row: usize,
    },

    /// A named cell/range reference (e.g., revenue, tax_rate)
    NamedRef {
        name: String,
    },

    /// A cell range (e.g., A1:B10)
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
    },

    /// A reference to another sheet: `Sheet2!A1`, `'My Sheet'!A1:B3`.
    ///
    /// `reference` is a [`Expr::CellRef`] or a [`Expr::Range`] of two cell
    /// references, read on the sheet called `sheet` (matched ignoring
    /// case). `sheet` is kept as written, without quotes.
    ///
    /// The node is a leaf: [`Expr::children`], [`Expr::walk`] and
    /// [`Expr::map_cell_refs`] do not look inside it, so code that only
    /// knows same-sheet references never mistakes `Sheet2!A1` for this
    /// sheet's `A1`. Code that handles references matches this variant.
    SheetRef {
        sheet: String,
        reference: Box<Expr>,
    },

    /// Addition
    Add(Box<Expr>, Box<Expr>),

    /// Subtraction
    Subtract(Box<Expr>, Box<Expr>),

    /// Multiplication
    Multiply(Box<Expr>, Box<Expr>),

    /// Division
    Divide(Box<Expr>, Box<Expr>),

    /// Exponentiation (`base ^ exponent`)
    Power(Box<Expr>, Box<Expr>),

    /// Text concatenation (`left & right`)
    Concat(Box<Expr>, Box<Expr>),

    /// Unary negation
    Negate(Box<Expr>),

    /// Function call (e.g., SUM(A1:A10))
    Function {
        name: String,
        args: Vec<Expr>,
    },

    /// Boolean literal (TRUE or FALSE)
    Boolean(bool),

    /// A reference to a row or column that has been deleted (`#REF!`).
    /// Evaluating it is an error.
    RefError,

    /// Comparison operators
    GreaterThan(Box<Expr>, Box<Expr>),
    LessThan(Box<Expr>, Box<Expr>),
    GreaterOrEqual(Box<Expr>, Box<Expr>),
    LessOrEqual(Box<Expr>, Box<Expr>),
    Equal(Box<Expr>, Box<Expr>),
    NotEqual(Box<Expr>, Box<Expr>),

    /// Logical operators
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
}

impl Expr {
    /// Create a number expression
    pub fn number(value: f64) -> Self {
        Self::Number(value)
    }

    /// Create a number with unit expression
    pub fn number_with_unit(value: f64, unit: impl Into<String>) -> Self {
        Self::NumberWithUnit {
            value,
            unit: unit.into(),
        }
    }

    /// Create a string literal expression
    pub fn string(value: impl Into<String>) -> Self {
        Self::String(value.into())
    }

    /// Create a cell reference
    pub fn cell_ref(col: impl Into<String>, row: usize) -> Self {
        Self::CellRef {
            col: col.into(),
            row,
        }
    }

    /// Create a named reference
    pub fn named_ref(name: impl Into<String>) -> Self {
        Self::NamedRef { name: name.into() }
    }

    /// Create a range
    pub fn range(start: Expr, end: Expr) -> Self {
        Self::Range {
            start: Box::new(start),
            end: Box::new(end),
        }
    }

    /// Create a reference to a cell or range (`reference`) on the sheet
    /// called `sheet`.
    pub fn sheet_ref(sheet: impl Into<String>, reference: Expr) -> Self {
        Self::SheetRef {
            sheet: sheet.into(),
            reference: Box::new(reference),
        }
    }

    /// Create an addition
    pub fn new_add(left: Expr, right: Expr) -> Self {
        Self::Add(Box::new(left), Box::new(right))
    }

    /// Create a subtraction
    pub fn new_subtract(left: Expr, right: Expr) -> Self {
        Self::Subtract(Box::new(left), Box::new(right))
    }

    /// Create a multiplication
    pub fn new_multiply(left: Expr, right: Expr) -> Self {
        Self::Multiply(Box::new(left), Box::new(right))
    }

    /// Create a division
    pub fn new_divide(left: Expr, right: Expr) -> Self {
        Self::Divide(Box::new(left), Box::new(right))
    }

    /// Create an exponentiation
    pub fn new_power(base: Expr, exponent: Expr) -> Self {
        Self::Power(Box::new(base), Box::new(exponent))
    }

    /// Create a text concatenation
    pub fn new_concat(left: Expr, right: Expr) -> Self {
        Self::Concat(Box::new(left), Box::new(right))
    }

    /// Create a negation
    pub fn negate(expr: Expr) -> Self {
        Self::Negate(Box::new(expr))
    }

    /// Create a function call
    pub fn function(name: impl Into<String>, args: Vec<Expr>) -> Self {
        Self::Function {
            name: name.into(),
            args,
        }
    }

    /// Create a boolean literal
    pub fn boolean(value: bool) -> Self {
        Self::Boolean(value)
    }

    /// Create a greater than comparison
    pub fn greater_than(left: Expr, right: Expr) -> Self {
        Self::GreaterThan(Box::new(left), Box::new(right))
    }

    /// Create a less than comparison
    pub fn less_than(left: Expr, right: Expr) -> Self {
        Self::LessThan(Box::new(left), Box::new(right))
    }

    /// Create a greater or equal comparison
    pub fn greater_or_equal(left: Expr, right: Expr) -> Self {
        Self::GreaterOrEqual(Box::new(left), Box::new(right))
    }

    /// Create a less or equal comparison
    pub fn less_or_equal(left: Expr, right: Expr) -> Self {
        Self::LessOrEqual(Box::new(left), Box::new(right))
    }

    /// Create an equality comparison
    pub fn equal(left: Expr, right: Expr) -> Self {
        Self::Equal(Box::new(left), Box::new(right))
    }

    /// Create a not equal comparison
    pub fn not_equal(left: Expr, right: Expr) -> Self {
        Self::NotEqual(Box::new(left), Box::new(right))
    }

    /// Create an AND logical operation
    pub fn and(left: Expr, right: Expr) -> Self {
        Self::And(Box::new(left), Box::new(right))
    }

    /// Create an OR logical operation
    pub fn or(left: Expr, right: Expr) -> Self {
        Self::Or(Box::new(left), Box::new(right))
    }

    /// Create a NOT logical operation
    pub fn new_not(expr: Expr) -> Self {
        Self::Not(Box::new(expr))
    }
}

impl Expr {
    /// The direct sub-expressions of this node, in source order.
    pub fn children(&self) -> Vec<&Expr> {
        match self {
            Expr::Number(_)
            | Expr::NumberWithUnit { .. }
            | Expr::String(_)
            | Expr::CellRef { .. }
            | Expr::NamedRef { .. }
            | Expr::SheetRef { .. }
            | Expr::Boolean(_)
            | Expr::RefError => Vec::new(),
            Expr::Range { start, end } => vec![start, end],
            Expr::Add(l, r)
            | Expr::Subtract(l, r)
            | Expr::Multiply(l, r)
            | Expr::Divide(l, r)
            | Expr::Power(l, r)
            | Expr::Concat(l, r)
            | Expr::GreaterThan(l, r)
            | Expr::LessThan(l, r)
            | Expr::GreaterOrEqual(l, r)
            | Expr::LessOrEqual(l, r)
            | Expr::Equal(l, r)
            | Expr::NotEqual(l, r)
            | Expr::And(l, r)
            | Expr::Or(l, r) => vec![l, r],
            Expr::Negate(e) | Expr::Not(e) => vec![e],
            Expr::Function { args, .. } => args.iter().collect(),
        }
    }

    /// Rebuild this node with each direct sub-expression replaced by
    /// `f(child)`. Leaves are returned unchanged.
    pub fn map_children(&self, f: &mut dyn FnMut(&Expr) -> Expr) -> Expr {
        let mut pair = |l: &Expr, r: &Expr| (Box::new(f(l)), Box::new(f(r)));
        match self {
            Expr::Number(_)
            | Expr::NumberWithUnit { .. }
            | Expr::String(_)
            | Expr::CellRef { .. }
            | Expr::NamedRef { .. }
            | Expr::SheetRef { .. }
            | Expr::Boolean(_)
            | Expr::RefError => self.clone(),
            Expr::Range { start, end } => {
                let (start, end) = pair(start, end);
                Expr::Range { start, end }
            }
            Expr::Add(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Add(l, r)
            }
            Expr::Subtract(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Subtract(l, r)
            }
            Expr::Multiply(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Multiply(l, r)
            }
            Expr::Divide(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Divide(l, r)
            }
            Expr::Power(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Power(l, r)
            }
            Expr::Concat(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Concat(l, r)
            }
            Expr::GreaterThan(l, r) => {
                let (l, r) = pair(l, r);
                Expr::GreaterThan(l, r)
            }
            Expr::LessThan(l, r) => {
                let (l, r) = pair(l, r);
                Expr::LessThan(l, r)
            }
            Expr::GreaterOrEqual(l, r) => {
                let (l, r) = pair(l, r);
                Expr::GreaterOrEqual(l, r)
            }
            Expr::LessOrEqual(l, r) => {
                let (l, r) = pair(l, r);
                Expr::LessOrEqual(l, r)
            }
            Expr::Equal(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Equal(l, r)
            }
            Expr::NotEqual(l, r) => {
                let (l, r) = pair(l, r);
                Expr::NotEqual(l, r)
            }
            Expr::And(l, r) => {
                let (l, r) = pair(l, r);
                Expr::And(l, r)
            }
            Expr::Or(l, r) => {
                let (l, r) = pair(l, r);
                Expr::Or(l, r)
            }
            Expr::Negate(e) => Expr::Negate(Box::new(f(e))),
            Expr::Not(e) => Expr::Not(Box::new(f(e))),
            Expr::Function { name, args } => Expr::Function {
                name: name.clone(),
                args: args.iter().map(f).collect(),
            },
        }
    }

    /// Rebuild the whole tree, replacing every cell reference with
    /// `f(col, row)`. Everything else is copied as is.
    pub fn map_cell_refs(&self, f: &dyn Fn(&str, usize) -> Expr) -> Expr {
        match self {
            Expr::CellRef { col, row } => f(col, *row),
            other => other.map_children(&mut |child| child.map_cell_refs(f)),
        }
    }

    /// Visit this node and every node beneath it, parents first.
    pub fn walk(&self, visit: &mut dyn FnMut(&Expr)) {
        visit(self);
        for child in self.children() {
            child.walk(visit);
        }
    }
}

/// Whether a sheet name must be quoted in a reference (`'My Sheet'!A1`).
///
/// A name may stand bare only when it is a plain identifier (an ASCII
/// letter or `_`, then letters, digits and `_`) that Excel cannot read as
/// something else: a cell reference (`A1`, `XFD12`; up to three letters, so
/// `Sheet2` stands bare), an R1C1 reference
/// (`R`, `C`, `R1C1`) or `TRUE`/`FALSE`. Every other name is quoted, which
/// Excel, LibreOffice and Gnumeric all accept, so the same text serves
/// formulas and the Excel export.
pub fn sheet_name_needs_quotes(name: &str) -> bool {
    let mut chars = name.chars();
    let identifier = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !identifier {
        return true;
    }
    let upper = name.to_ascii_uppercase();
    if upper == "TRUE" || upper == "FALSE" {
        return true;
    }
    // One to three letters then digits: an A1 reference (Excel's columns
    // end at XFD, so `Sheet2` is a name).
    let letters = upper.chars().take_while(char::is_ascii_alphabetic).count();
    let rest = &upper[letters..];
    if (1..=3).contains(&letters) && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    // R, C, R1, C1, RC, R1C1, ...: an R1C1 reference.
    let r1c1 = upper
        .strip_prefix('R')
        .map(|s| s.trim_start_matches(|c: char| c.is_ascii_digit()))
        .unwrap_or(&upper);
    let r1c1 = r1c1
        .strip_prefix('C')
        .map(|s| s.trim_start_matches(|c: char| c.is_ascii_digit()))
        .unwrap_or(r1c1);
    r1c1.is_empty()
}

/// Whether two sheet names name the same sheet. Sheet names are compared
/// ignoring case, as Excel compares them and as the workbook's
/// unique-name rule does.
pub fn sheet_names_match(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// A sheet name as written before `!` in a reference: bare when it can be,
/// otherwise in single quotes with each `'` doubled
/// (see [`sheet_name_needs_quotes`]).
pub fn quote_sheet_name(name: &str) -> std::borrow::Cow<'_, str> {
    if sheet_name_needs_quotes(name) {
        std::borrow::Cow::Owned(format!("'{}'", name.replace('\'', "''")))
    } else {
        std::borrow::Cow::Borrowed(name)
    }
}

// Formula text (without the leading `=`) that parses back to an equal
// tree: strings escape `"` as `""`, and the logical nodes are written as
// the `AND`, `OR` and `NOT` functions.
impl Expr {
    /// Binding strength of the node's operator, following the grammar:
    /// comparison < `&` < `+ -` < `* /` < `^` < unary minus < everything else.
    fn precedence(&self) -> u8 {
        match self {
            Expr::GreaterThan(..)
            | Expr::LessThan(..)
            | Expr::GreaterOrEqual(..)
            | Expr::LessOrEqual(..)
            | Expr::Equal(..)
            | Expr::NotEqual(..) => 1,
            Expr::Concat(..) => 2,
            Expr::Add(..) | Expr::Subtract(..) => 3,
            Expr::Multiply(..) | Expr::Divide(..) => 4,
            Expr::Power(..) => 5,
            Expr::Negate(..) => 6,
            // A negative literal prints with a leading minus, like a negation.
            Expr::Number(n) if *n < 0.0 => 6,
            Expr::NumberWithUnit { value, .. } if *value < 0.0 => 6,
            _ => 7,
        }
    }

    /// Print `self` as an operand of an operator of strength `parent`,
    /// in brackets when it would otherwise bind differently. Operators are
    /// left-associative, so a right operand of equal strength needs them.
    fn fmt_operand(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        parent: u8,
        is_right: bool,
    ) -> std::fmt::Result {
        let own = self.precedence();
        if own < parent || (is_right && own == parent) {
            write!(f, "({})", self)
        } else {
            write!(f, "{}", self)
        }
    }

    fn fmt_binary(
        &self,
        f: &mut std::fmt::Formatter<'_>,
        left: &Expr,
        op: &str,
        right: &Expr,
    ) -> std::fmt::Result {
        let precedence = self.precedence();
        left.fmt_operand(f, precedence, false)?;
        write!(f, " {} ", op)?;
        right.fmt_operand(f, precedence, true)
    }
}

/// Prints a formula the parser reads back to the same tree, with only the
/// brackets precedence requires (`A1 + A2 * 2`, `(A1 + A2) * 2`).
impl std::fmt::Display for Expr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Expr::Number(n) => write!(f, "{}", n),
            Expr::NumberWithUnit { value, unit } => write!(f, "{}{}", value, unit),
            Expr::String(s) => write!(f, "\"{}\"", s.replace('"', "\"\"")),
            Expr::CellRef { col, row } => write!(f, "{}{}", col, row),
            Expr::NamedRef { name } => write!(f, "{}", name),
            Expr::Range { start, end } => write!(f, "{}:{}", start, end),
            Expr::SheetRef { sheet, reference } => {
                write!(f, "{}!{}", quote_sheet_name(sheet), reference)
            }
            Expr::Add(l, r) => self.fmt_binary(f, l, "+", r),
            Expr::Subtract(l, r) => self.fmt_binary(f, l, "-", r),
            Expr::Multiply(l, r) => self.fmt_binary(f, l, "*", r),
            Expr::Divide(l, r) => self.fmt_binary(f, l, "/", r),
            Expr::Power(l, r) => self.fmt_binary(f, l, "^", r),
            Expr::Concat(l, r) => self.fmt_binary(f, l, "&", r),
            Expr::Negate(e) => {
                write!(f, "-")?;
                // Brackets around a nested minus keep "--" out of the text.
                e.fmt_operand(f, 6, true)
            }
            Expr::Function { name, args } => {
                write!(f, "{}(", name)?;
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", arg)?;
                }
                write!(f, ")")
            }
            Expr::Boolean(b) => write!(f, "{}", if *b { "TRUE" } else { "FALSE" }),
            Expr::RefError => write!(f, "#REF!"),
            Expr::GreaterThan(l, r) => self.fmt_binary(f, l, ">", r),
            Expr::LessThan(l, r) => self.fmt_binary(f, l, "<", r),
            Expr::GreaterOrEqual(l, r) => self.fmt_binary(f, l, ">=", r),
            Expr::LessOrEqual(l, r) => self.fmt_binary(f, l, "<=", r),
            Expr::Equal(l, r) => self.fmt_binary(f, l, "=", r),
            Expr::NotEqual(l, r) => self.fmt_binary(f, l, "<>", r),
            Expr::And(l, r) => write!(f, "AND({}, {})", l, r),
            Expr::Or(l, r) => write!(f, "OR({}, {})", l, r),
            Expr::Not(e) => write!(f, "NOT({})", e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expr_display() {
        let expr = Expr::new_add(Expr::number(1.0), Expr::number(2.0));
        assert_eq!(format!("{}", expr), "1 + 2");

        let expr = Expr::new_multiply(
            Expr::number_with_unit(100.0, "m"),
            Expr::number_with_unit(2.0, "m"),
        );
        assert_eq!(format!("{}", expr), "100m * 2m");

        let expr = Expr::cell_ref("A", 1);
        assert_eq!(format!("{}", expr), "A1");
    }

    #[test]
    fn sheet_names_are_quoted_exactly_when_needed() {
        let cell = |sheet: &str| Expr::sheet_ref(sheet, Expr::cell_ref("A", 1)).to_string();
        assert_eq!(cell("Sheet2"), "Sheet2!A1");
        assert_eq!(cell("_data"), "_data!A1");
        assert_eq!(cell("Data_2024x"), "Data_2024x!A1");
        assert_eq!(cell("Sheet10"), "Sheet10!A1");
        assert_eq!(cell("Q1"), "'Q1'!A1");
        assert_eq!(cell("My Sheet"), "'My Sheet'!A1");
        assert_eq!(cell("Bob's"), "'Bob''s'!A1");
        assert_eq!(cell("2024"), "'2024'!A1");
        assert_eq!(cell("A1"), "'A1'!A1");
        assert_eq!(cell("xfd99"), "'xfd99'!A1");
        assert_eq!(cell("R1C1"), "'R1C1'!A1");
        assert_eq!(cell("r"), "'r'!A1");
        assert_eq!(cell("RC"), "'RC'!A1");
        assert_eq!(cell("TRUE"), "'TRUE'!A1");
        assert_eq!(cell("Données"), "'Données'!A1");
        assert_eq!(cell("a.b"), "'a.b'!A1");
        // Not references, so bare.
        assert_eq!(cell("Rate"), "Rate!A1");
        assert_eq!(cell("Cost"), "Cost!A1");
        assert_eq!(cell("A1B"), "A1B!A1");
        let range = Expr::sheet_ref(
            "My Sheet",
            Expr::range(Expr::cell_ref("A", 1), Expr::cell_ref("B", 3)),
        );
        assert_eq!(range.to_string(), "'My Sheet'!A1:B3");
    }

    #[test]
    fn test_expr_constructors() {
        let num = Expr::number(42.0);
        assert!(matches!(num, Expr::Number(42.0)));

        let with_unit = Expr::number_with_unit(100.0, "m");
        assert!(matches!(
            with_unit,
            Expr::NumberWithUnit { value: 100.0, .. }
        ));

        let cell = Expr::cell_ref("B", 5);
        assert!(matches!(cell, Expr::CellRef { col, row: 5 } if col == "B"));
    }
}
