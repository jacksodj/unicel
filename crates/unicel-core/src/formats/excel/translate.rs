//! Translate a Unicel formula into an Excel formula that computes the same
//! number from the exported raw values.
//!
//! Unicel's value for a formula cell is a number in the cell's storage unit.
//! Excel sees only the raw numbers of the exported cells, so wherever the
//! engine converts a value (adding `1 m + 50 cm`, cancelling `MB * $/KB`,
//! `CONVERT`) the Excel formula must apply the same factor explicitly.
//!
//! The translator does not re-derive unit algebra. It asks the real engine:
//! the unit of any operand is found by evaluating that operand as the
//! formula's cell would (`Workbook::evaluate_expr`), and conversion
//! factors come from [`Arithmetic`] itself (`align` for additive operations
//! and comparisons, `multiply`/`divide` on unit values for the scale factor
//! of a product), at the workbook's currency rates as the formulas were
//! evaluated. Functions are exported according to their
//! [`FunctionSpec::excel`](crate::core::formula::FunctionSpec) annotation.
//!
//! The translator works on the AST only: it never rewrites formula text.
//! Its output is an [`XExpr`] tree printed with one precedence table.

use super::conversions::{ConversionTable, FactorKind};
use super::plain::PlainError;
use crate::core::address::{column_to_number, number_to_column, CellAddr, CellRange};
use crate::core::cell::CellValue;
use crate::core::formula::ast::quote_sheet_name;
use crate::core::formula::Category;
use crate::core::formula::{
    Arithmetic, EvalError, EvalResult, EvalValue, ExcelExport, Expr, FunctionRegistry,
};
use crate::core::table::Sheet;
use crate::core::units::{parse_unit, Unit, UnitLibrary};
use crate::core::workbook::Workbook;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;

/// How one formula cell is exported.
#[derive(Debug, Clone, PartialEq)]
pub enum Translation {
    /// An Excel formula (without the leading `=`) that computes Unicel's
    /// value from the exported cells.
    Formula(String),
    /// The cell is written as its computed value; `reason` says why.
    ValueOnly { reason: String },
}

impl Translation {
    /// The Excel formula, if the cell is exported as one.
    pub fn formula(&self) -> Option<&str> {
        match self {
            Translation::Formula(f) => Some(f),
            Translation::ValueOnly { .. } => None,
        }
    }

    /// Why the cell is exported as a value, if it is.
    pub fn value_only_reason(&self) -> Option<&str> {
        match self {
            Translation::Formula(_) => None,
            Translation::ValueOnly { reason } => Some(reason),
        }
    }
}

// ---------------------------------------------------------------------------
// Excel expression tree and printer
// ---------------------------------------------------------------------------

/// A binary Excel operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Concat,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

/// Precedence of unary minus (higher than every binary operator, as in
/// Excel and Unicel: `-2^2` is 4).
const UNARY_PRECEDENCE: u8 = 6;
/// Precedence of atoms (literals, references, calls).
const ATOM_PRECEDENCE: u8 = 7;

impl BinOp {
    /// Excel's precedence: comparison < `&` < `+ -` < `* /` < `^`.
    pub fn precedence(self) -> u8 {
        match self {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 1,
            BinOp::Concat => 2,
            BinOp::Add | BinOp::Sub => 3,
            BinOp::Mul | BinOp::Div => 4,
            BinOp::Pow => 5,
        }
    }

    /// The operator as written in a formula.
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Eq => "=",
            BinOp::Ne => "<>",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::Concat => "&",
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Pow => "^",
        }
    }

    /// The operator written as `symbol`, if there is one.
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        [
            BinOp::Eq,
            BinOp::Ne,
            BinOp::Lt,
            BinOp::Le,
            BinOp::Gt,
            BinOp::Ge,
            BinOp::Concat,
            BinOp::Add,
            BinOp::Sub,
            BinOp::Mul,
            BinOp::Div,
            BinOp::Pow,
        ]
        .into_iter()
        .find(|op| op.symbol() == symbol)
    }
}

/// An Excel formula as a tree. [`fmt::Display`] prints it with the minimum
/// parentheses that keep the tree's grouping.
#[derive(Debug, Clone, PartialEq)]
pub enum XExpr {
    Number(f64),
    Text(String),
    Bool(bool),
    /// An A1 reference, e.g. `C3`, or on another sheet, `'My Sheet'!C3`.
    Ref(String),
    /// A range between two A1 references; the first may carry the sheet
    /// (`Data!C1:E3`).
    Range(String, String),
    /// A defined name.
    Name(String),
    Binary(BinOp, Box<XExpr>, Box<XExpr>),
    Negate(Box<XExpr>),
    Call(String, Vec<XExpr>),
}

impl XExpr {
    /// A binary node.
    pub fn binary(op: BinOp, left: XExpr, right: XExpr) -> Self {
        XExpr::Binary(op, Box::new(left), Box::new(right))
    }

    fn precedence(&self) -> u8 {
        match self {
            XExpr::Binary(op, ..) => op.precedence(),
            XExpr::Negate(_) => UNARY_PRECEDENCE,
            XExpr::Number(n) if n.is_sign_negative() => UNARY_PRECEDENCE,
            _ => ATOM_PRECEDENCE,
        }
    }

    /// Whether every number in the tree can be written as a literal.
    fn is_printable(&self) -> bool {
        match self {
            XExpr::Number(n) => n.is_finite(),
            XExpr::Binary(_, l, r) => l.is_printable() && r.is_printable(),
            XExpr::Negate(e) => e.is_printable(),
            XExpr::Call(_, args) => args.iter().all(XExpr::is_printable),
            _ => true,
        }
    }
}

impl fmt::Display for XExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let operand = |f: &mut fmt::Formatter<'_>, e: &XExpr, parens: bool| {
            if parens {
                write!(f, "({e})")
            } else {
                write!(f, "{e}")
            }
        };
        match self {
            XExpr::Number(n) if n.is_sign_negative() && *n != 0.0 => write!(f, "-{}", -n),
            XExpr::Number(n) => write!(f, "{}", n.abs()),
            XExpr::Text(s) => write!(f, "\"{}\"", s.replace('"', "\"\"")),
            XExpr::Bool(b) => write!(f, "{}", if *b { "TRUE" } else { "FALSE" }),
            XExpr::Ref(r) | XExpr::Name(r) => write!(f, "{r}"),
            XExpr::Range(a, b) => write!(f, "{a}:{b}"),
            XExpr::Binary(op, l, r) => {
                // Operators are left-associative, so a right operand of equal
                // precedence was grouped explicitly and keeps its parentheses
                // (`a-(b+c)`, `a/(b*c)`, `2^(3^2)`).
                operand(f, l, l.precedence() < op.precedence())?;
                write!(f, "{}", op.symbol())?;
                operand(f, r, r.precedence() <= op.precedence())
            }
            XExpr::Negate(e) => {
                write!(f, "-")?;
                operand(f, e, e.precedence() < UNARY_PRECEDENCE)
            }
            XExpr::Call(name, args) => {
                write!(f, "{name}(")?;
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{arg}")?;
                }
                write!(f, ")")
            }
        }
    }
}

/// The Excel A1 reference of a Unicel cell in the doubled-column layout
/// (Unicel column n is Excel column 2n - 1; its unit goes in column 2n).
pub fn excel_ref(col: &str, row: usize) -> Option<String> {
    let n = column_to_number(col).ok()?;
    Some(format!("{}{}", number_to_column(2 * n - 1).ok()?, row))
}

// ---------------------------------------------------------------------------
// Translator
// ---------------------------------------------------------------------------

/// Evaluates an Excel formula with plain numbers (see [`super::plain`]).
pub type PlainEval<'a> = dyn Fn(&str) -> Result<EvalResult, PlainError> + 'a;

/// What the translator needs to know about the sheet being exported.
pub struct TranslateContext<'a> {
    /// The workbook (the unit oracle: sub-expressions are evaluated in it).
    pub workbook: &'a Workbook,
    /// Index of the sheet the formula lives on.
    pub sheet_index: usize,
    /// Named references that exist as Excel defined names.
    pub defined_names: &'a HashSet<String>,
    /// Unit library (for conversion factors).
    pub library: &'a UnitLibrary,
    /// The function registry whose `excel` annotations drive export.
    pub registry: &'a FunctionRegistry,
    /// Conversion factors registered so far.
    pub conversions: &'a RefCell<ConversionTable>,
    /// Plain-number evaluation of candidate formulas, used to decide how to
    /// export a function whose arguments carry different units. Without it
    /// such calls are exported as values.
    pub plain: Option<&'a PlainEval<'a>>,
}

/// Translate a formula. Pure: reads the workbook, writes nothing but the
/// conversion table.
pub fn translate(expr: &Expr, ctx: &TranslateContext<'_>) -> Translation {
    match (Translator { ctx }).expr(expr) {
        Ok(x) => {
            if let Some(reason) = super::limits::excel_rejects(&x) {
                Translation::ValueOnly { reason }
            } else if x.is_printable() {
                Translation::Formula(x.to_string())
            } else {
                Translation::ValueOnly {
                    reason: "a number in the formula cannot be written in Excel".to_string(),
                }
            }
        }
        Err(reason) => Translation::ValueOnly { reason },
    }
}

/// What an exported formula computes differently in another spreadsheet
/// application, if anything. The cell is still exported as a formula
/// (Excel and LibreOffice compute it as Unicel does); the note tells the
/// reader which application would show something else, and what.
pub fn compatibility_note(expr: &Expr, ctx: &TranslateContext<'_>) -> Option<String> {
    let translator = Translator { ctx };
    let mut notes: Vec<&'static str> = Vec::new();
    expr.walk(&mut |node| {
        if let Expr::Function { name, args } = node {
            if let Some(note) = translator.gnumeric_difference(&name.to_uppercase(), args) {
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
    });
    (!notes.is_empty()).then(|| notes.join(" "))
}

type Translated = Result<XExpr, String>;

struct Translator<'c, 'a> {
    ctx: &'c TranslateContext<'a>,
}

impl Translator<'_, '_> {
    /// The engine's value for a sub-expression.
    fn eval(&self, expr: &Expr) -> Result<EvalResult, EvalError> {
        self.ctx.workbook.evaluate_expr(self.ctx.sheet_index, expr)
    }

    /// The sheet a reference reads: the formula's own (`None`) or the one
    /// named, with the name as Excel writes it before `!` (`Data!`,
    /// `'My Sheet'!`; empty for the formula's own sheet).
    fn target_sheet(&self, name: Option<&str>) -> Result<(&Sheet, String), String> {
        let workbook = self.ctx.workbook;
        let index = match name {
            None => self.ctx.sheet_index,
            Some(name) => workbook.sheet_index(name).ok_or_else(|| {
                format!("the formula refers to a sheet '{name}' that does not exist")
            })?,
        };
        let sheet = workbook
            .get_sheet(index)
            .ok_or_else(|| "the formula's sheet does not exist".to_string())?;
        let prefix = match name {
            None => String::new(),
            // Excel writes `'Bob''s'!A1`, but Gnumeric cannot read the
            // doubled apostrophe, so the export would depend on the
            // application (see D39).
            Some(_) if sheet.name().contains('\'') => {
                return Err(format!(
                    "the sheet name '{}' contains an apostrophe, which other spreadsheet \
                     applications cannot read in a formula",
                    sheet.name()
                ))
            }
            Some(_) => format!("{}!", quote_sheet_name(sheet.name())),
        };
        Ok((sheet, prefix))
    }

    /// A range argument (`A1:B3` or `Data!A1:B3`): the sheet it reads and
    /// the rectangle. `None` for any other argument.
    fn range_target(&self, expr: &Expr) -> Option<Result<(&Sheet, CellRange), String>> {
        let (name, start, end) = match expr {
            Expr::Range { start, end } => (None, start, end),
            Expr::SheetRef { sheet, reference } => match reference.as_ref() {
                Expr::Range { start, end } => (Some(sheet.as_str()), start, end),
                _ => return None,
            },
            _ => return None,
        };
        let corner = |e: &Expr| match e {
            Expr::CellRef { col, row } => Ok(CellAddr::new(col.clone(), *row)),
            _ => Err("a range must join two cell references".to_string()),
        };
        Some((|| {
            let (sheet, _) = self.target_sheet(name)?;
            let range =
                CellRange::new(&corner(start)?, &corner(end)?).map_err(|e| e.to_string())?;
            Ok((sheet, range))
        })())
    }

    /// A cell reference or a range, on the formula's own sheet (`sheet` is
    /// `None`) or on another, in Excel's syntax with the doubled layout.
    fn reference(&self, sheet: Option<&str>, reference: &Expr) -> Translated {
        let (_, prefix) = self.target_sheet(sheet)?;
        match reference {
            Expr::CellRef { col, row } => excel_ref(col, *row)
                .map(|r| XExpr::Ref(format!("{prefix}{r}")))
                .ok_or_else(|| format!("invalid cell reference {col}{row}")),
            Expr::Range { start, end } => match (start.as_ref(), end.as_ref()) {
                (Expr::CellRef { col: c1, row: r1 }, Expr::CellRef { col: c2, row: r2 }) => {
                    match (excel_ref(c1, *r1), excel_ref(c2, *r2)) {
                        (Some(a), Some(b)) => Ok(XExpr::Range(format!("{prefix}{a}"), b)),
                        _ => Err("invalid range".to_string()),
                    }
                }
                _ => Err("a range must join two cell references".to_string()),
            },
            _ => Err("a sheet reference must name a cell or a range".to_string()),
        }
    }

    /// The engine's arithmetic at the workbook's currency rates, as its
    /// formulas were evaluated, so every factor the export writes (a
    /// currency conversion included) is the one Unicel applied.
    fn arithmetic(&self) -> Arithmetic<'_> {
        Arithmetic::with_rates(self.ctx.library, self.ctx.workbook.unit_preferences())
    }

    fn expr(&self, expr: &Expr) -> Translated {
        match expr {
            Expr::Number(n) => Ok(XExpr::Number(*n)),
            // A unit literal is its number in its own unit; the operation
            // around it applies any conversion.
            Expr::NumberWithUnit { value, .. } => Ok(XExpr::Number(*value)),
            Expr::String(s) => Ok(XExpr::Text(s.clone())),
            Expr::Boolean(b) => Ok(XExpr::Bool(*b)),
            Expr::RefError => Err("the formula refers to a deleted row or column".to_string()),
            Expr::CellRef { .. } | Expr::Range { .. } => self.reference(None, expr),
            Expr::SheetRef { sheet, reference } => self.reference(Some(sheet), reference),
            Expr::NamedRef { name } => {
                if self.ctx.defined_names.contains(name) {
                    Ok(XExpr::Name(name.clone()))
                } else {
                    Err(format!(
                        "'{name}' is not a named range that exists in the Excel file"
                    ))
                }
            }
            Expr::Add(l, r) => self.additive(BinOp::Add, l, r),
            Expr::Subtract(l, r) => self.additive(BinOp::Sub, l, r),
            Expr::Multiply(l, r) => self.product(BinOp::Mul, l, r),
            Expr::Divide(l, r) => self.product(BinOp::Div, l, r),
            Expr::Power(l, r) => Ok(XExpr::binary(BinOp::Pow, self.expr(l)?, self.expr(r)?)),
            Expr::Concat(l, r) => self.concat(l, r),
            Expr::Negate(e) => Ok(XExpr::Negate(Box::new(self.expr(e)?))),
            Expr::GreaterThan(l, r) => self.comparison(BinOp::Gt, l, r),
            Expr::LessThan(l, r) => self.comparison(BinOp::Lt, l, r),
            Expr::GreaterOrEqual(l, r) => self.comparison(BinOp::Ge, l, r),
            Expr::LessOrEqual(l, r) => self.comparison(BinOp::Le, l, r),
            Expr::Equal(l, r) => self.comparison(BinOp::Eq, l, r),
            Expr::NotEqual(l, r) => self.comparison(BinOp::Ne, l, r),
            Expr::And(l, r) => Ok(XExpr::Call(
                "AND".to_string(),
                vec![self.expr(l)?, self.expr(r)?],
            )),
            Expr::Or(l, r) => Ok(XExpr::Call(
                "OR".to_string(),
                vec![self.expr(l)?, self.expr(r)?],
            )),
            Expr::Not(e) => Ok(XExpr::Call("NOT".to_string(), vec![self.expr(e)?])),
            Expr::Function { name, args } => self.function(name, args),
        }
    }

    // --- operators -------------------------------------------------------

    /// `l + r` / `l - r`: the engine converts the right operand to the left
    /// operand's unit; text makes `+` a concatenation.
    fn additive(&self, op: BinOp, l: &Expr, r: &Expr) -> Translated {
        let (lx, rx) = (self.expr(l)?, self.expr(r)?);
        match (self.eval(l), self.eval(r)) {
            (Ok(a), Ok(b)) if op == BinOp::Add && (a.is_text() || b.is_text()) => Ok(
                XExpr::binary(BinOp::Concat, self.as_text(lx, &a)?, self.as_text(rx, &b)?),
            ),
            (Ok(a), Ok(b)) if a.is_number() && b.is_number() => {
                let rx = self.converted(rx, &b.unit, &a.unit)?;
                Ok(XExpr::binary(op, lx, rx))
            }
            // The engine fails here; the formula fails in Excel too.
            _ => Ok(XExpr::binary(op, lx, rx)),
        }
    }

    /// `l * r` / `l / r`: units combine; cancelling across scales applies a
    /// factor, which the engine reports for the unit values `1 ul` and `1 ur`.
    fn product(&self, op: BinOp, l: &Expr, r: &Expr) -> Translated {
        let (lx, rx) = (self.expr(l)?, self.expr(r)?);
        let plain = XExpr::binary(op, lx, rx);
        let (Ok(a), Ok(b)) = (self.eval(l), self.eval(r)) else {
            return Ok(plain);
        };
        if !(a.is_number() && b.is_number()) {
            return Ok(plain);
        }
        let one = |unit: &Unit| EvalResult::new(1.0, unit.clone());
        let arithmetic = self.arithmetic();
        let scaled = match op {
            BinOp::Mul => arithmetic.multiply(&one(&a.unit), &one(&b.unit)),
            _ => arithmetic.divide(&one(&a.unit), &one(&b.unit)),
        };
        let Ok(factor) = scaled.map(|s| s.as_number().unwrap_or(1.0)) else {
            return Ok(plain);
        };
        if factor == 1.0 {
            return Ok(plain);
        }
        let entry = self.ctx.conversions.borrow_mut().register(
            FactorKind::Scale(op.symbol()),
            &a.unit.to_string(),
            &b.unit.to_string(),
            factor,
            0.0,
        );
        Ok(XExpr::binary(
            BinOp::Mul,
            plain,
            XExpr::Name(entry.multiplier_name()),
        ))
    }

    /// Comparisons convert the right operand to the left operand's unit.
    /// A boolean compared with a number or text is refused: Excel and
    /// Gnumeric put every boolean above every number (`TRUE>5`), while
    /// LibreOffice compares it as 1 or 0.
    fn comparison(&self, op: BinOp, l: &Expr, r: &Expr) -> Translated {
        let (lx, rx) = (self.expr(l)?, self.expr(r)?);
        if let (Ok(a), Ok(b)) = (self.eval(l), self.eval(r)) {
            if a.is_boolean() != b.is_boolean() {
                return Err(
                    "a TRUE/FALSE value is compared with a number or text, which spreadsheet \
                     applications order differently"
                        .to_string(),
                );
            }
        }
        match (self.eval(l), self.eval(r)) {
            (Ok(a), Ok(b)) if a.is_number() && b.is_number() => {
                let rx = self.converted(rx, &b.unit, &a.unit)?;
                Ok(XExpr::binary(op, lx, rx))
            }
            _ => Ok(XExpr::binary(op, lx, rx)),
        }
    }

    /// `l & r`: both operands as Unicel displays them.
    fn concat(&self, l: &Expr, r: &Expr) -> Translated {
        let (lx, rx) = (self.expr(l)?, self.expr(r)?);
        match (self.eval(l), self.eval(r)) {
            (Ok(a), Ok(b)) => Ok(XExpr::binary(
                BinOp::Concat,
                self.as_text(lx, &a)?,
                self.as_text(rx, &b)?,
            )),
            _ => Ok(XExpr::binary(BinOp::Concat, lx, rx)),
        }
    }

    /// An operand joined to text: Unicel writes a number with its unit
    /// (`5 m`), text as it is, and a boolean as `TRUE`, which only Excel
    /// and Gnumeric do too (LibreOffice writes 1).
    fn as_text(&self, x: XExpr, value: &EvalResult) -> Translated {
        if value.is_boolean() {
            return Err(
                "a TRUE/FALSE value is joined to text, which LibreOffice writes as 1 or 0"
                    .to_string(),
            );
        }
        let Some(n) = value.as_number() else {
            return Ok(x);
        };
        if !excel_text_matches(n) {
            return Err(format!(
                "Excel would write the number {n} differently when joining it to text"
            ));
        }
        if value.unit.is_dimensionless() {
            Ok(x)
        } else if value.unit.canonical() == "%" {
            // Unicel writes the fraction 0.15 as "15%"; the number joined
            // to the text is the scaled one, so that is the one to check.
            if !excel_text_matches(n * 100.0) {
                return Err(format!(
                    "Excel would write the percentage {} differently when joining it to text",
                    n * 100.0
                ));
            }
            Ok(XExpr::binary(
                BinOp::Concat,
                XExpr::binary(BinOp::Mul, x, XExpr::Number(100.0)),
                XExpr::Text("%".to_string()),
            ))
        } else {
            Ok(XExpr::binary(
                BinOp::Concat,
                x,
                XExpr::Text(format!(" {}", value.unit)),
            ))
        }
    }

    /// `x`, a value in unit `from`, expressed in unit `to` the way
    /// `Arithmetic::align` does it. Incompatible units are left alone: the
    /// engine then works on the raw numbers (or fails).
    fn converted(&self, x: XExpr, from: &Unit, to: &Unit) -> Translated {
        if from.is_equal(to) {
            return Ok(x);
        }
        let arithmetic = self.arithmetic();
        let align = |v: f64| {
            arithmetic
                .align(&EvalResult::new(v, from.clone()), to, "export")
                .ok()
        };
        if align(1.0).is_none() {
            return Ok(x);
        }
        match affine(
            align,
            self.ctx
                .library
                .get_conversion(from.canonical(), to.canonical()),
        ) {
            Some((m, o)) => Ok(self.apply_conversion(x, from, to, m, o)),
            None => Err(format!(
                "the conversion from {from} to {to} is not a linear map"
            )),
        }
    }

    fn apply_conversion(&self, x: XExpr, from: &Unit, to: &Unit, m: f64, o: f64) -> XExpr {
        if m == 1.0 && o == 0.0 {
            return x;
        }
        let entry = self.ctx.conversions.borrow_mut().register(
            FactorKind::Convert,
            &from.to_string(),
            &to.to_string(),
            m,
            o,
        );
        let scaled = XExpr::binary(BinOp::Mul, x, XExpr::Name(entry.multiplier_name()));
        if entry.has_offset() {
            XExpr::binary(BinOp::Add, scaled, XExpr::Name(entry.offset_name()))
        } else {
            scaled
        }
    }

    // --- functions -------------------------------------------------------

    fn function(&self, name: &str, args: &[Expr]) -> Translated {
        let Some(function) = self.ctx.registry.get(name) else {
            return Err(format!("{name} is not a known function"));
        };
        let spec = function.spec();
        if !spec.arity.accepts(args.len()) {
            return Err(format!("{} has the wrong number of arguments", spec.name));
        }
        self.booleans_are_portable(spec.name, args)?;
        if let Some(portable) = self.portable(spec.name, args) {
            return portable;
        }
        match spec.excel {
            ExcelExport::Native => self.native(spec.name, spec.name, args),
            ExcelExport::Renamed(excel_name) => self.native(spec.name, excel_name, args),
            ExcelExport::Operator(symbol) => match (BinOp::from_symbol(symbol), args) {
                (Some(op), [l, r]) => match op {
                    BinOp::Add | BinOp::Sub => self.additive(op, l, r),
                    BinOp::Mul | BinOp::Div => self.product(op, l, r),
                    BinOp::Concat => self.concat(l, r),
                    BinOp::Pow => Ok(XExpr::binary(op, self.expr(l)?, self.expr(r)?)),
                    _ => self.comparison(op, l, r),
                },
                _ => Err(format!(
                    "{} cannot be written as the operator {symbol}",
                    spec.name
                )),
            },
            ExcelExport::Custom => self.custom(spec.name, args),
            ExcelExport::ValueOnly => Err(format!("{} has no Excel equivalent", spec.name)),
        }
    }

    /// Refuse a call that would read a boolean where spreadsheet
    /// applications disagree about it (D39).
    ///
    /// Unicel computes with `TRUE` and `FALSE` as Excel does, but
    /// LibreOffice stores them as the numbers 1 and 0: there `LEN(TRUE)` is
    /// 1, `ISNUMBER(TRUE)` is TRUE, `SUM` adds a boolean cell in a range
    /// and `"x"&TRUE` is `x1`. Gnumeric, for its part, ignores a boolean
    /// typed directly into `SUM`, `AVERAGE` and the other aggregates,
    /// which Excel documents as counted. So a boolean may reach only the
    /// places where all of them agree: the logical functions (`AND`, `OR`,
    /// `NOT`, `XOR`), the conditions and results of `IF`, `IFS`,
    /// `IFERROR`, `IFNA`, the results of `SWITCH` and `CHOOSE`, the tests
    /// `ISBLANK`, `ISERROR`, `ISERR`, `ISNA` and `COUNTA`, which only ask
    /// whether a value is there, and a function that reads one number
    /// (`ROUND(TRUE, 0)` is 1 everywhere; dates before March 1900 are
    /// refused by `portable` as for any number). Arithmetic on a boolean
    /// (`TRUE+1`) agrees everywhere and is not a function call.
    fn booleans_are_portable(&self, name: &str, args: &[Expr]) -> Result<(), String> {
        let category = self
            .ctx
            .registry
            .get(name)
            .map(|function| function.spec().category);
        for (index, arg) in args.iter().enumerate() {
            if boolean_safe(name, category, index, args.len()) || !self.carries_boolean(arg) {
                continue;
            }
            return Err(format!(
                "{name} is given a TRUE/FALSE value, which spreadsheet applications read \
                 differently there (LibreOffice reads it as the number 1 or 0)"
            ));
        }
        Ok(())
    }

    /// Whether an argument is a boolean, or a range holding one.
    fn carries_boolean(&self, arg: &Expr) -> bool {
        match self.range_target(arg) {
            Some(Ok((sheet, range))) => sheet
                .cells_in(&range)
                .into_iter()
                .any(|(_, cell)| cell.is_boolean()),
            Some(Err(_)) => false,
            None => self.eval(arg).is_ok_and(|v| v.is_boolean()),
        }
    }

    /// Calls whose result depends on which spreadsheet application opens
    /// the file are written in a form every application computes the same
    /// way, or as their value. `None` means the call needs no such care.
    fn portable(&self, name: &str, args: &[Expr]) -> Option<Translated> {
        // A boolean is the number 1 or 0 to every date function.
        let number = |expr: &Expr| self.eval(expr).ok().and_then(|v| v.as_numeric());
        match name {
            // Only the newest Excel has XLOOKUP (LibreOffice 24 and Excel
            // 2019 do not); an exact first-to-last lookup is INDEX/MATCH.
            "XLOOKUP" => Some(self.xlookup(args)),

            // Excel adds 1900 to a year below 1900; LibreOffice reads a
            // two-digit year as 19xx or 20xx. Writing the sum is the same
            // in both.
            "DATE" => {
                // LibreOffice refuses a month or day beyond a 16-bit number.
                if args[1..]
                    .iter()
                    .any(|a| number(a).is_some_and(|n| n.abs() > 32_767.0))
                {
                    return Some(Err(
                        "a month or day this large is refused by other spreadsheet applications"
                            .to_string(),
                    ));
                }
                let year = number(&args[0])?;
                if !(0.0..1900.0).contains(&year) {
                    return None;
                }
                Some((|| {
                    let year = XExpr::binary(
                        BinOp::Add,
                        XExpr::Call("TRUNC".to_string(), vec![self.expr(&args[0])?]),
                        XExpr::Number(1900.0),
                    );
                    Ok(XExpr::Call(
                        "DATE".to_string(),
                        vec![year, self.expr(&args[1])?, self.expr(&args[2])?],
                    ))
                })())
            }

            // Excel drops the fraction of an hour, minute or second;
            // LibreOffice carries it over. TRUNC makes both drop it.
            "TIME" => {
                if !args.iter().any(|a| number(a).is_some_and(|n| n.fract() != 0.0)) {
                    return None;
                }
                Some(
                    args.iter()
                        .map(|a| Ok(XExpr::Call("TRUNC".to_string(), vec![self.expr(a)?])))
                        .collect::<Result<Vec<_>, String>>()
                        .map(|parts| XExpr::Call("TIME".to_string(), parts)),
                )
            }

            // Excel's calendar has a 29 February 1900 that other
            // applications do not, so a date before 1 March 1900 means a
            // different day elsewhere.
            "YEAR" | "MONTH" | "DAY" | "WEEKDAY" | "EDATE" | "EOMONTH" | "DATEDIF" | "DAYS" => {
                let dates = if matches!(name, "DATEDIF" | "DAYS") { 2 } else { 1 };
                let early = args
                    .iter()
                    .take(dates)
                    .any(|a| number(a).is_some_and(|serial| serial < 61.0));
                if early {
                    return Some(Err(
                        "a date before 1 March 1900 is a different day in other spreadsheet applications"
                            .to_string(),
                    ));
                }
                // Excel and LibreOffice read the DATEDIF unit in either
                // case; Gnumeric only in lower case.
                match (name, args.get(2)) {
                    ("DATEDIF", Some(Expr::String(unit)))
                        if unit.chars().any(char::is_uppercase) =>
                    {
                        Some((|| {
                            Ok(XExpr::Call(
                                "DATEDIF".to_string(),
                                vec![
                                    self.expr(&args[0])?,
                                    self.expr(&args[1])?,
                                    XExpr::Text(unit.to_lowercase()),
                                ],
                            ))
                        })())
                    }
                    _ => None,
                }
            }

            // A format that is not a real format code (a number, or text
            // with stray digits or no placeholder) is printed differently
            // by each application: `TEXT(3, 2.5)` is "23.5" in Excel and
            // "2.5" elsewhere.
            "TEXT" => {
                let format = self.eval(&args[1]).ok();
                let code = format.as_ref().and_then(|value| value.as_text());
                let genuine = code.is_some_and(|code| {
                    code.trim().eq_ignore_ascii_case("general")
                        || (!code.chars().any(|c| ('1'..='9').contains(&c))
                            && code.chars().any(|c| "0#?ymdhsYMDHS".contains(c)))
                });
                (!genuine).then(|| {
                    Err(
                        "the format is not a number format code; spreadsheet applications print it differently"
                            .to_string(),
                    )
                })
            }

            // Excel refuses a count above 32767 here; other applications
            // replace to the end of the text. A start that large is not
            // known to be read alike either.
            "REPLACE" => args[1..3]
                .iter()
                .any(|a| number(a).is_some_and(|n| n > 32_767.0))
                .then(|| {
                    Err(
                        "a position or count above 32767 is refused by Excel".to_string(),
                    )
                }),

            // With several most-frequent values, applications disagree on
            // which one MODE returns.
            "MODE" => self.mode_is_tied(args).then(|| {
                Err("several values tie for the mode; spreadsheet applications return different ones"
                    .to_string())
            }),

            _ => None,
        }
    }

    /// `XLOOKUP(value, lookup, return, [if_not_found], [match_mode],
    /// [search_mode])` as `INDEX(return, MATCH(value, lookup, 0))`, for an
    /// exact match searched first to last.
    fn xlookup(&self, args: &[Expr]) -> Translated {
        let setting = |index: usize, default: f64| match args.get(index) {
            None => Some(default),
            Some(expr) => self.eval(expr).ok().and_then(|v| v.as_number()),
        };
        if setting(4, 0.0) != Some(0.0) || setting(5, 1.0) != Some(1.0) {
            return Err("this XLOOKUP match or search mode has no portable form".to_string());
        }
        // MATCH reads `*` and `?` as wildcards; an exact XLOOKUP does not.
        if let Ok(value) = self.eval(&args[0]) {
            if value.as_text().is_some_and(|t| t.contains(['*', '?', '~'])) {
                return Err("the lookup text contains wildcard characters".to_string());
            }
        }
        let found = XExpr::Call(
            "INDEX".to_string(),
            vec![
                self.expr(&args[2])?,
                XExpr::Call(
                    "MATCH".to_string(),
                    vec![
                        self.expr(&args[0])?,
                        self.expr(&args[1])?,
                        XExpr::Number(0.0),
                    ],
                ),
            ],
        );
        match args.get(3) {
            Some(fallback) => Ok(XExpr::Call(
                "IFNA".to_string(),
                vec![found, self.expr(fallback)?],
            )),
            None => Ok(found),
        }
    }

    /// Whether more than one value shares the highest count among the
    /// numbers `MODE` would read.
    /// The five places where Gnumeric 1.12 answers differently from Excel
    /// (and from LibreOffice and Unicel). See D44 and D53.
    fn gnumeric_difference(&self, name: &str, args: &[Expr]) -> Option<&'static str> {
        let number = |expr: &Expr| self.eval(expr).ok().and_then(|v| v.as_numeric());
        let call = |name: &str, args: &[Expr]| Expr::function(name, args.to_vec());
        let single_cell = |expr: &Expr| match expr {
            Expr::CellRef { .. } => true,
            Expr::SheetRef { reference, .. } if matches!(**reference, Expr::CellRef { .. }) => true,
            _ => matches!(
                self.range_target(expr),
                Some(Ok((_, range)))
                    if range.first_col() == range.last_col()
                        && range.first_row() == range.last_row()
            ),
        };
        match name {
            "FACT" if args.len() == 1 && number(&args[0]).is_some_and(|n| n.fract() != 0.0) => {
                Some("Gnumeric interpolates FACT of a fraction; Excel drops the fraction.")
            }
            "GCD" | "LCM"
                if args.iter().any(|a| number(a).is_some_and(|n| n.abs() < 1.0))
                    || number(&call(name, args)) == Some(0.0) =>
            {
                Some("Gnumeric gives #NUM! for GCD or LCM with an argument below 1; Excel reads it as 0.")
            }
            "MAXIFS" | "MINIFS"
                if args.len() >= 3 && number(&call("COUNTIFS", &args[1..])) == Some(0.0) =>
            {
                Some("Gnumeric gives #DIV/0! for MAXIFS or MINIFS when nothing meets the criteria; Excel gives 0.")
            }
            "RANK"
                if matches!(
                    self.eval(&call(name, args)),
                    Err(EvalError::NotAvailable(_))
                ) =>
            {
                Some("Gnumeric gives a rank for a number that is not in the list; Excel gives #N/A.")
            }
            "INDEX" if !args.is_empty() && single_cell(&args[0]) => {
                Some("Gnumeric gives #REF! for INDEX into a single cell; Excel returns the cell.")
            }
            "XLOOKUP" if args.len() >= 3 && single_cell(&args[2]) => {
                Some("Gnumeric gives #REF! for INDEX into a single cell; Excel returns the cell.")
            }
            _ => None,
        }
    }

    fn mode_is_tied(&self, args: &[Expr]) -> bool {
        let mut values: Vec<f64> = Vec::new();
        for arg in args {
            if let Some(target) = self.range_target(arg) {
                let Ok((sheet, range)) = target else {
                    return true;
                };
                values.extend(
                    sheet
                        .cells_in(&range)
                        .into_iter()
                        .filter_map(|(_, cell)| cell.as_number()),
                );
            } else if let Some(n) = self.eval(arg).ok().and_then(|v| v.as_number()) {
                values.push(n);
            }
        }
        let mut counts: Vec<(u64, usize)> = Vec::new();
        for value in values {
            match counts.iter_mut().find(|(bits, _)| *bits == value.to_bits()) {
                Some((_, count)) => *count += 1,
                None => counts.push((value.to_bits(), 1)),
            }
        }
        let highest = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
        counts.iter().filter(|(_, count)| *count == highest).count() > 1
    }

    /// Dedicated rewrites for functions annotated `Custom`.
    fn custom(&self, name: &str, args: &[Expr]) -> Translated {
        match (name, args) {
            // `x%` and PERCENT(x) hold the fraction; the unit only changes
            // how Unicel displays it.
            ("PERCENT", [x]) => self.expr(x),
            ("CONVERT", [value, target]) => self.convert(value, target),
            ("ROUND", [x]) => Ok(XExpr::Call(
                "ROUND".to_string(),
                vec![self.expr(x)?, XExpr::Number(0.0)],
            )),
            ("ROUND", [x, digits]) => Ok(XExpr::Call(
                "ROUND".to_string(),
                vec![self.expr(x)?, self.expr(digits)?],
            )),
            // Excel's FLOOR needs a significance; INT is "round down".
            ("FLOOR", [x]) => Ok(XExpr::Call("INT".to_string(), vec![self.expr(x)?])),
            ("CEILING", [x]) => Ok(XExpr::Call(
                "CEILING".to_string(),
                vec![self.expr(x)?, XExpr::Number(1.0)],
            )),
            ("CEILING" | "FLOOR", [x, significance]) => {
                let (xx, sx) = (self.expr(x)?, self.expr(significance)?);
                let sx = match (self.eval(x), self.eval(significance)) {
                    // The engine converts a significance with a unit to the
                    // value's unit; a bare number on either side is raw.
                    (Ok(v), Ok(s))
                        if v.is_number()
                            && s.is_number()
                            && !v.unit.is_dimensionless()
                            && !s.unit.is_dimensionless() =>
                    {
                        self.converted(sx, &s.unit, &v.unit)?
                    }
                    _ => sx,
                };
                Ok(XExpr::Call(name.to_string(), vec![xx, sx]))
            }
            _ => Err(format!("{name} has no Excel rewrite")),
        }
    }

    /// `CONVERT(value, target)` is `value * factor (+ offset)`.
    fn convert(&self, value: &Expr, target: &Expr) -> Translated {
        let call = Expr::function("CONVERT", vec![value.clone(), target.clone()]);
        let (from, to) = match (self.eval(value), self.eval(&call)) {
            (Ok(v), Ok(t)) if v.is_number() => (v.unit, t.unit),
            _ => return Err("CONVERT fails in Unicel".to_string()),
        };
        let x = self.expr(value)?;
        if from.is_equal(&to) {
            return Ok(x);
        }
        // The conversion service, as the CONVERT function uses it.
        let library = self.ctx.library;
        let converter = self.arithmetic().converter();
        let convert = |v: f64| converter.convert_unit(v, &from, &to).ok();
        match affine(
            convert,
            library.get_conversion(from.canonical(), to.canonical()),
        ) {
            Some((m, o)) => Ok(self.apply_conversion(x, &from, &to, m, o)),
            None => Err(format!(
                "the conversion from {from} to {to} is not a linear map"
            )),
        }
    }

    /// A function Excel has under `excel_name` with the same arguments.
    ///
    /// Emitted as is when every numeric input shares one unit (or none has
    /// a unit), because the engine then computes on the same numbers Excel
    /// sees. Otherwise the engine may convert some inputs: two candidates
    /// (raw, and scalar arguments converted to the first value's unit) are
    /// checked against the engine at the actual values and at perturbed
    /// ones, and the first that always agrees is used.
    fn native(&self, unicel_name: &str, excel_name: &str, args: &[Expr]) -> Translated {
        let category = self
            .ctx
            .registry
            .get(unicel_name)
            .map(|function| function.spec().category);
        let translated = args
            .iter()
            .map(|a| self.expr(a))
            .collect::<Result<Vec<_>, _>>()?;
        let call = XExpr::Call(excel_name.to_string(), translated.clone());

        let mut units: Vec<Unit> = Vec::new();
        let mut range_units: Vec<Unit> = Vec::new();
        let mut scalars: Vec<Option<EvalResult>> = Vec::with_capacity(args.len());
        for arg in args {
            if let Some(target) = self.range_target(arg) {
                let unit = self.range_unit(target?)?;
                if let Some(unit) = unit {
                    units.push(unit.clone());
                    range_units.push(unit);
                }
                scalars.push(None);
            } else {
                match self.eval(arg) {
                    Ok(v) if v.is_number() => {
                        units.push(v.unit.clone());
                        scalars.push(Some(v));
                    }
                    _ => scalars.push(None),
                }
            }
        }
        if units.windows(2).all(|w| w[0].is_equal(&w[1])) {
            return Ok(call);
        }

        // Inputs in different units.
        let target = units[0].clone();
        let mut conversions: Vec<Option<(Unit, f64, f64)>> = vec![None; args.len()];
        let mut convertible = range_units.iter().all(|u| u.is_equal(&target));
        for (slot, value) in conversions.iter_mut().zip(&scalars) {
            let Some(value) = value else { continue };
            if value.unit.is_equal(&target) || !value.unit.is_compatible(&target) {
                continue;
            }
            let arithmetic = self.arithmetic();
            let align = |v: f64| {
                arithmetic
                    .align(&EvalResult::new(v, value.unit.clone()), &target, "export")
                    .ok()
            };
            match affine(
                align,
                self.ctx
                    .library
                    .get_conversion(value.unit.canonical(), target.canonical()),
            ) {
                Some((m, o)) => *slot = Some((value.unit.clone(), m, o)),
                None => convertible = false,
            }
        }
        let has_conversion = conversions.iter().any(Option::is_some);

        let names = (unicel_name, excel_name);
        let raw = |_: usize, x: XExpr| x;
        if self.agrees_with_engine(names, args, &scalars, &translated, &raw) {
            return Ok(call);
        }
        // A lookup searches its range arguments as they are stored; a
        // converted copy is not a range Excel can search.
        if convertible && has_conversion && category != Some(Category::Lookup) {
            let snapshot = self.ctx.conversions.borrow().clone();
            let convert = |i: usize, x: XExpr| match &conversions[i] {
                Some((from, m, o)) => self.apply_conversion(x, from, &target, *m, *o),
                None => x,
            };
            if self.agrees_with_engine(names, args, &scalars, &translated, &convert) {
                let args = translated
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| convert(i, x))
                    .collect();
                return Ok(XExpr::Call(excel_name.to_string(), args));
            }
            *self.ctx.conversions.borrow_mut() = snapshot;
        }
        if range_units.windows(2).any(|w| !w[0].is_equal(&w[1])) {
            return Err("range mixes units".to_string());
        }
        Err(format!(
            "the arguments of {excel_name} are in different units"
        ))
    }

    /// The single unit of the numbers in a range, `None` when it holds no
    /// numbers. A range mixing units, or holding an error (Unicel skips it,
    /// Excel propagates it), cannot be exported natively.
    fn range_unit(&self, (sheet, range): (&Sheet, CellRange)) -> Result<Option<Unit>, String> {
        let mut unit: Option<Unit> = None;
        for (addr, cell) in sheet.cells_in(&range) {
            match cell.value() {
                CellValue::Number(_) => match &unit {
                    None => unit = Some(cell.storage_unit().clone()),
                    Some(u) if u.is_equal(cell.storage_unit()) => {}
                    Some(_) => return Err("range mixes units".to_string()),
                },
                CellValue::Error(_) => {
                    return Err(format!("range contains a cell in error ({addr})"));
                }
                // Skipped by Unicel's aggregates and by Excel's alike.
                CellValue::Text(_) | CellValue::Boolean(_) | CellValue::Empty => {}
            }
        }
        Ok(unit)
    }

    /// Whether the call, with scalar arguments rewritten by `candidate`,
    /// computes the engine's value at the actual arguments and at perturbed
    /// ones. Ranges and non-numeric arguments are left as they are.
    fn agrees_with_engine(
        &self,
        (unicel_name, excel_name): (&str, &str),
        args: &[Expr],
        scalars: &[Option<EvalResult>],
        translated: &[XExpr],
        candidate: &dyn Fn(usize, XExpr) -> XExpr,
    ) -> bool {
        let Some(plain) = self.ctx.plain else {
            return false;
        };
        // Units must survive being written as a literal.
        let literal_units: Option<Vec<Option<String>>> = scalars
            .iter()
            .map(|s| match s {
                None => Some(None),
                Some(v) if v.unit.is_dimensionless() => Some(None),
                Some(v) => {
                    let text = v.unit.to_string();
                    parse_unit(&text, self.ctx.library)
                        .ok()
                        .filter(|parsed| parsed.is_equal(&v.unit))
                        .map(|_| Some(text))
                }
            })
            .collect();
        let Some(literal_units) = literal_units else {
            return false;
        };

        const PROBES: [(f64, f64, f64, f64); 6] = [
            (1.0, 0.0, 0.0, 0.0),
            (1.37, 0.29, 0.5, 0.5),
            (-0.61, -0.17, 0.25, 0.25),
            (2.3, 0.4, -1.5, -1.5),
            (2.0, 0.0, 1.0, 0.0),
            (-1.0, 0.0, 3.0, 1.0),
        ];
        let mut compared = 0;
        for (scale, scale_step, shift, shift_step) in PROBES {
            let mut engine_args = Vec::with_capacity(args.len());
            let mut excel_args = Vec::with_capacity(args.len());
            for (i, arg) in args.iter().enumerate() {
                match (&scalars[i], &literal_units[i]) {
                    (Some(v), unit) => {
                        let s = scale + scale_step * i as f64;
                        let t = shift + shift_step * i as f64;
                        let w = v.as_number().unwrap_or(0.0) * s + t;
                        engine_args.push(match unit {
                            Some(unit) => Expr::number_with_unit(w, unit.clone()),
                            None => Expr::number(w),
                        });
                        excel_args.push(candidate(i, XExpr::Number(w)));
                    }
                    (None, _) => {
                        engine_args.push(arg.clone());
                        excel_args.push(candidate(i, translated[i].clone()));
                    }
                }
            }
            // Probes where the engine fails or leaves the real numbers say
            // nothing about the candidate.
            let expected = match self.eval(&Expr::function(unicel_name, engine_args)) {
                Ok(v) if v.as_number().is_none_or(f64::is_finite) => v,
                _ => continue,
            };
            let formula = XExpr::Call(excel_name.to_string(), excel_args);
            if !formula.is_printable() {
                return false;
            }
            match plain(&formula.to_string()) {
                Ok(actual) if values_agree(&expected, &actual) => compared += 1,
                _ => return false,
            }
        }
        compared >= 3
    }
}

/// The affine map `f(x) = m*x + o` behind a conversion, taken from the
/// library's direct factor when it reproduces `f`, otherwise from `f(0)` and
/// `f(1)`. `None` when `f` is not affine.
fn affine(
    f: impl Fn(f64) -> Option<f64>,
    direct: Option<&crate::core::units::ConversionFactor>,
) -> Option<(f64, f64)> {
    let (f0, f1, f10) = (f(0.0)?, f(1.0)?, f(10.0)?);
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0);
    if let Some(d) = direct {
        if close(d.offset, f0) && close(d.multiplier + d.offset, f1) {
            return Some((d.multiplier, d.offset));
        }
    }
    let (m, o) = (f1 - f0, f0);
    close(m * 10.0 + o, f10).then_some((m, o))
}

/// Whether Excel turns `n` into the same text Unicel does when joining it
/// to a string. Unicel prints the shortest exact form; Excel prints up to
/// 15 significant digits and switches to scientific notation for very
/// small or large numbers. The two agree on "ordinary" numbers.
fn excel_text_matches(n: f64) -> bool {
    if !n.is_finite() {
        return false;
    }
    if n == 0.0 {
        return !n.is_sign_negative();
    }
    let a = n.abs();
    if !(1e-4..1e15).contains(&a) {
        return false;
    }
    let digits: String = n.to_string().chars().filter(char::is_ascii_digit).collect();
    digits.trim_start_matches('0').trim_end_matches('0').len() <= 15
}

/// Whether argument `index` of a call to `name` (with `count` arguments,
/// in `category`) may be a boolean in an exported formula: every
/// spreadsheet application reads it there as Excel does. See
/// `Translator::booleans_are_portable`.
fn boolean_safe(name: &str, category: Option<Category>, index: usize, count: usize) -> bool {
    match name {
        // Tests of truth, and values passed through unread.
        "AND" | "OR" | "NOT" | "XOR" | "IF" | "IFS" | "IFERROR" | "IFNA" | "TRUE" | "FALSE"
        | "ISBLANK" | "ISERROR" | "ISERR" | "ISNA" | "COUNTA" => true,
        // The results, not the value compared or the index.
        "SWITCH" => index > 0 && (index.is_multiple_of(2) || index == count - 1),
        "CHOOSE" => index > 0,
        // Lists of numbers outside the aggregate categories.
        "PRODUCT" | "SUMSQ" | "SUMPRODUCT" | "GCD" | "LCM" | "NPV" | "IRR" => false,
        // Excel refuses a logical value in these (#VALUE!); LibreOffice and
        // Gnumeric read it as 1.
        _ if crate::core::formula::functions::refuses_logicals(name) => false,
        // A single number (ABS, ROUND, PMT, DATE, ...): every application
        // reads TRUE as 1 there. Lists, text, lookups and type tests are
        // where they part.
        _ => !matches!(
            category,
            Some(
                Category::Aggregate
                    | Category::Statistical
                    | Category::Text
                    | Category::Lookup
                    | Category::Information
            )
        ),
    }
}

/// Whether two evaluation results are the same value, within the export's
/// tolerance (relative 1e-9, absolute 1e-12; text exactly; a boolean only
/// equals the same boolean, never a number).
pub(crate) fn values_agree(expected: &EvalResult, actual: &EvalResult) -> bool {
    match (&expected.value, &actual.value) {
        (EvalValue::Number(a), EvalValue::Number(b)) => numbers_agree(*a, *b),
        (EvalValue::Text(a), EvalValue::Text(b)) => a == b,
        (EvalValue::Boolean(a), EvalValue::Boolean(b)) => a == b,
        _ => false,
    }
}

/// Numeric equality within relative 1e-9 or absolute 1e-12.
pub(crate) fn numbers_agree(a: f64, b: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        return false;
    }
    if a == b {
        return true;
    }
    let diff = (a - b).abs();
    diff <= 1e-12 || diff <= 1e-9 * a.abs().max(b.abs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::cell::Cell;
    use crate::core::formula::parse_formula;

    fn print(formula: &str) -> String {
        // Translate a formula over an empty sheet; only structure matters.
        let workbook = Workbook::new("t");
        let names = HashSet::new();
        let library = UnitLibrary::new();
        let conversions = RefCell::new(ConversionTable::default());
        let ctx = TranslateContext {
            workbook: &workbook,
            sheet_index: 0,
            defined_names: &names,
            library: &library,
            registry: FunctionRegistry::standard(),
            conversions: &conversions,
            plain: None,
        };
        match translate(&parse_formula(formula).unwrap(), &ctx) {
            Translation::Formula(f) => f,
            Translation::ValueOnly { reason } => format!("VALUE ONLY: {reason}"),
        }
    }

    #[test]
    fn parenthesises_by_precedence_and_associativity() {
        assert_eq!(print("=10-(2+3)"), "10-(2+3)");
        assert_eq!(print("=10-2+3"), "10-2+3");
        assert_eq!(print("=12/(2*3)"), "12/(2*3)");
        assert_eq!(print("=12/2*3"), "12/2*3");
        assert_eq!(print("=2^(3^2)"), "2^(3^2)");
        assert_eq!(print("=2^3^2"), "2^3^2");
        assert_eq!(print("=(1+2)^2"), "(1+2)^2");
        assert_eq!(print("=-2^2"), "-2^2");
        assert_eq!(print("=-(2^2)"), "-(2^2)");
        assert_eq!(print("=-(1+2)"), "-(1+2)");
        assert_eq!(print("=2*(3+4)"), "2*(3+4)");
        assert_eq!(print("=(2*3)+4"), "2*3+4");
        assert_eq!(print("=1+(2+3)"), "1+(2+3)");
        assert_eq!(print("=\"a\"&(\"b\"&\"c\")"), "\"a\"&(\"b\"&\"c\")");
        assert_eq!(print("=(1+2)&\"x\""), "1+2&\"x\"");
        assert_eq!(print("=1&(2+3)"), "1&2+3");
        assert_eq!(print("=(1<2)=(3<4)"), "1<2=(3<4)");
        assert_eq!(print("=1<2+3"), "1<2+3");
        assert_eq!(print("=(1&2)<\"3\""), "1&2<\"3\"");
    }

    #[test]
    fn literals_print_as_excel_accepts_them() {
        assert_eq!(print("=5m + 2m"), "5+2");
        assert_eq!(print("=\"say \"\"hi\"\"\""), "\"say \"\"hi\"\"\"");
        assert_eq!(print("=50%"), "0.5");
        assert_eq!(print("=TRUE"), "TRUE");
        assert_eq!(
            XExpr::binary(BinOp::Sub, XExpr::Number(1.0), XExpr::Number(-2.0)).to_string(),
            "1--2"
        );
        assert_eq!(XExpr::Number(-0.0).to_string(), "0");
    }

    #[test]
    fn cell_references_follow_the_doubled_layout() {
        assert_eq!(print("=A1+B2"), "A1+C2");
        assert_eq!(print("=SUM(B1:C10)"), "SUM(C1:E10)");
        assert_eq!(excel_ref("Z", 1).unwrap(), "AY1");
        assert_eq!(excel_ref("AA", 7).unwrap(), "BA7");
    }

    #[test]
    fn unicel_only_functions_never_reach_excel_by_name() {
        assert_eq!(print("=GT(1, 2)"), "1>2");
        assert_eq!(print("=NE(1, 2)"), "1<>2");
        assert_eq!(print("=LTE(1, 2)"), "1<=2");
        assert_eq!(print("=PERCENT(0.25)"), "0.25");
        assert_eq!(print("=CEIL(2.5)"), "CEILING(2.5,1)");
        assert_eq!(print("=FLOOR(2.5)"), "INT(2.5)");
        assert_eq!(print("=ROUND(2.567)"), "ROUND(2.567,0)");
        assert_eq!(print("=ROUND(2.567, 2)"), "ROUND(2.567,2)");
        assert!(print("=NO_SUCH(1)").starts_with("VALUE ONLY"));
        assert!(print("=tax_rate * 2").starts_with("VALUE ONLY"));
    }

    #[test]
    fn booleans_are_written_as_excel_booleans() {
        assert_eq!(print("=IF(1>2, 3, 4)"), "IF(1>2,3,4)");
        assert_eq!(print("=IF(1>2, 3>4, 4)"), "IF(1>2,3>4,4)");
        assert_eq!(print("=AND(1, 0)"), "AND(1,0)");
        assert_eq!(print("=(1>2)*5"), "(1>2)*5");
        assert_eq!(print("=TRUE"), "TRUE");
        assert_eq!(print("=TRUE+1"), "TRUE+1");
        assert_eq!(print("=NOT(OR(TRUE, 1<2))"), "NOT(OR(TRUE,1<2))");
        assert_eq!(print("=TRUE=(1<2)"), "TRUE=(1<2)");
        assert_eq!(
            print("=SWITCH(1, 1, TRUE, FALSE)"),
            "SWITCH(1,1,TRUE,FALSE)"
        );
    }

    #[test]
    fn booleans_that_applications_read_differently_are_values() {
        // LibreOffice reads TRUE as the number 1 in all of these.
        for formula in [
            "=SUM(TRUE, 2)",
            "=LEN(1>2)",
            "=ISNUMBER(TRUE)",
            "=TRUE>5",
            "=\"x\"&TRUE",
            "=SWITCH(TRUE, 1, 2, 3)",
            "=CHOOSE(TRUE, 1, 2)",
        ] {
            assert!(print(formula).starts_with("VALUE ONLY"), "{formula}");
        }
    }

    fn unit_sheet() -> (Workbook, UnitLibrary) {
        let library = UnitLibrary::new();
        let mut sheet = Workbook::new("t");
        let unit = |s: &str| parse_unit(s, &library).unwrap();
        sheet
            .set_cell(0, CellAddr::new("A", 1), Cell::new(1.0, unit("m")))
            .unwrap();
        sheet
            .set_cell(0, CellAddr::new("A", 2), Cell::new(50.0, unit("cm")))
            .unwrap();
        sheet
            .set_cell(0, CellAddr::new("A", 3), Cell::new(20.0, unit("C")))
            .unwrap();
        sheet
            .set_cell(0, CellAddr::new("A", 4), Cell::new(68.0, unit("F")))
            .unwrap();
        sheet
            .set_cell(0, CellAddr::new("A", 5), Cell::new(100.0, unit("MB")))
            .unwrap();
        sheet
            .set_cell(0, CellAddr::new("A", 6), Cell::new(2.0, unit("$/KB")))
            .unwrap();
        (sheet, library)
    }

    fn translate_on(
        workbook: &Workbook,
        library: &UnitLibrary,
        formula: &str,
    ) -> (String, ConversionTable) {
        let names = HashSet::new();
        let conversions = RefCell::new(ConversionTable::default());
        let ctx = TranslateContext {
            workbook,
            sheet_index: 0,
            defined_names: &names,
            library,
            registry: FunctionRegistry::standard(),
            conversions: &conversions,
            plain: None,
        };
        let out = match translate(&parse_formula(formula).unwrap(), &ctx) {
            Translation::Formula(f) => f,
            Translation::ValueOnly { reason } => format!("VALUE ONLY: {reason}"),
        };
        (out, conversions.into_inner())
    }

    #[test]
    fn additions_convert_the_right_operand() {
        let (sheet, library) = unit_sheet();
        let (f, table) = translate_on(&sheet, &library, "=A1+A2");
        assert_eq!(f, "A1+A2*cm_to_m_m");
        assert_eq!(table.entries()[0].multiplier, 0.01);
        let (f, _) = translate_on(&sheet, &library, "=A1-(A2+A2)");
        assert_eq!(f, "A1-(A2+A2)*cm_to_m_m");
        let (f, table) = translate_on(&sheet, &library, "=A3+A4");
        assert_eq!(f, "A3+(A4*f_to_c_m+f_to_c_o)");
        assert!(table.entries()[0].has_offset());
        let (f, _) = translate_on(&sheet, &library, "=A1>A2");
        assert_eq!(f, "A1>A2*cm_to_m_m");
        // Incompatible units: the engine adds the raw numbers.
        let (f, _) = translate_on(&sheet, &library, "=A1+A3");
        assert_eq!(f, "A1+A3");
    }

    #[test]
    fn products_apply_the_engine_scale_factor() {
        let (sheet, library) = unit_sheet();
        let (f, table) = translate_on(&sheet, &library, "=A5*A6");
        assert_eq!(f, "A5*A6*scale_mb_times_dollar_per_kb_m");
        assert_eq!(table.entries()[0].multiplier, 1024.0);
        let (f, _) = translate_on(&sheet, &library, "=A1*A1");
        assert_eq!(f, "A1*A1");
    }

    #[test]
    fn custom_handlers() {
        let (sheet, library) = unit_sheet();
        let (f, _) = translate_on(&sheet, &library, "=CONVERT(A1, 1cm)");
        assert_eq!(f, "A1*m_to_cm_m");
        let (f, table) = translate_on(&sheet, &library, "=CONVERT(A3, 1F)");
        assert_eq!(f, "A3*c_to_f_m+c_to_f_o");
        assert_eq!(table.entries()[0].multiplier, 1.8);
        assert_eq!(table.entries()[0].offset, 32.0);
        let (f, _) = translate_on(&sheet, &library, "=2*CONVERT(A3, 1F)");
        assert_eq!(f, "2*(A3*c_to_f_m+c_to_f_o)");
        let (f, _) = translate_on(&sheet, &library, "=CONVERT(A1, 1m)");
        assert_eq!(f, "A1");
        let (f, _) = translate_on(&sheet, &library, "=CEILING(A1, 30cm)");
        assert_eq!(f, "CEILING(A1,30*cm_to_m_m)");
        let (f, _) = translate_on(&sheet, &library, "=CEILING(A1, 0.3)");
        assert_eq!(f, "CEILING(A1,0.3)");
        let (f, _) = translate_on(&sheet, &library, "=PERCENT(A5/A5)");
        assert_eq!(f, "A5/A5");
        let (f, _) = translate_on(&sheet, &library, "=A1&\"!\"");
        assert_eq!(f, "A1&\" m\"&\"!\"");
    }

    #[test]
    fn mixed_units_without_a_checker_are_value_only() {
        let (sheet, library) = unit_sheet();
        let (f, _) = translate_on(&sheet, &library, "=SUM(A1, A2)");
        assert!(f.starts_with("VALUE ONLY"), "{f}");
        let (f, _) = translate_on(&sheet, &library, "=SUM(A1:A2)");
        assert_eq!(f, "VALUE ONLY: range mixes units");
        let (f, _) = translate_on(&sheet, &library, "=SUM(A1, A1)");
        assert_eq!(f, "SUM(A1,A1)");
    }

    #[test]
    fn excel_number_text() {
        assert!(excel_text_matches(42.0));
        assert!(excel_text_matches(2.75));
        assert!(excel_text_matches(-0.5));
        assert!(!excel_text_matches(0.1 + 0.2));
        assert!(!excel_text_matches(1e-7));
        assert!(!excel_text_matches(1e16));
    }
}
