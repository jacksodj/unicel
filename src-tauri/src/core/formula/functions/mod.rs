//! Formula functions: the contract every function implements, and the
//! registry the evaluator looks them up in.
//!
//! Adding a function means writing one `fn(&CallScope, &[Expr])`, describing
//! it with a [`FunctionSpec`], and registering it in the module for its
//! category. The evaluator, the Excel exporter and the function catalogue all
//! read the same spec, so nothing else has to change.

mod aggregate;
pub mod baseline;
pub mod catalog;
mod conditional;
mod datetime;
mod financial;
mod information;
mod logical;
mod lookup;
mod math;
mod statistical;
mod text;
mod unit_functions;

use super::arithmetic::Arithmetic;
use super::ast::Expr;
use super::context::{CellContent, EvalContext, Grid};
use super::evaluator::Evaluator;
use super::value::{EvalError, EvalResult};
use crate::core::address::{CellAddr, CellRange};
use crate::core::units::{Unit, UnitLibrary};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// How many arguments a function accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    /// Exactly this many.
    Exact(usize),
    /// Between the two bounds, inclusive.
    Between(usize, usize),
    /// This many or more.
    AtLeast(usize),
    /// Any number, including none.
    Any,
}

impl Arity {
    /// Whether `count` arguments satisfy this arity.
    pub fn accepts(&self, count: usize) -> bool {
        match *self {
            Arity::Exact(n) => count == n,
            Arity::Between(min, max) => (min..=max).contains(&count),
            Arity::AtLeast(min) => count >= min,
            Arity::Any => true,
        }
    }

    /// Human-readable form, e.g. "exactly 2 arguments".
    pub fn describe(&self) -> String {
        let plural = |n: usize| if n == 1 { "argument" } else { "arguments" };
        match *self {
            Arity::Exact(n) => format!("exactly {} {}", n, plural(n)),
            Arity::Between(min, max) => format!("{} to {} arguments", min, max),
            Arity::AtLeast(n) => format!("at least {} {}", n, plural(n)),
            Arity::Any => "any number of arguments".to_string(),
        }
    }
}

/// Broad grouping used by the function catalogue and documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Aggregate,
    Math,
    Statistical,
    Logical,
    Units,
    Text,
    Lookup,
    Information,
    DateTime,
    Financial,
}

impl Category {
    /// Display name of the category.
    pub fn label(&self) -> &'static str {
        match self {
            Category::Aggregate => "Aggregate",
            Category::Math => "Math",
            Category::Statistical => "Statistical",
            Category::Logical => "Logical",
            Category::Units => "Units",
            Category::Text => "Text",
            Category::Lookup => "Lookup",
            Category::Information => "Information",
            Category::DateTime => "Date and time",
            Category::Financial => "Financial",
        }
    }
}

/// How a call to the function is written when a workbook is exported to Excel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcelExport {
    /// Excel has a function with this name and the same arguments.
    Native,
    /// Same arguments under a different Excel name.
    Renamed(&'static str),
    /// A two-argument function that Excel writes as an infix operator.
    Operator(&'static str),
    /// The exporter has a dedicated rewrite for this function.
    Custom,
    /// Excel has no equivalent; the exporter writes the computed value.
    ValueOnly,
}

/// Static description of a function. One spec is the single source of truth
/// for lookup, argument checking, documentation and Excel export.
#[derive(Debug, Clone, Copy)]
pub struct FunctionSpec {
    /// Canonical upper-case name.
    pub name: &'static str,
    /// Other names that resolve to the same function.
    pub aliases: &'static [&'static str],
    /// Accepted argument counts.
    pub arity: Arity,
    /// Catalogue grouping.
    pub category: Category,
    /// Call shape shown to users, e.g. `ROUND(value, [decimals])`.
    pub signature: &'static str,
    /// One-line description of what the function returns.
    pub summary: &'static str,
    /// How the result unit follows from the argument units.
    pub units: &'static str,
    /// How the function is exported to Excel.
    pub excel: ExcelExport,
}

impl FunctionSpec {
    /// Whether the function returns a different value each time it is
    /// evaluated (the clock and random numbers). Such a result cannot be
    /// compared with a later evaluation.
    pub fn is_volatile(&self) -> bool {
        matches!(self.name, "NOW" | "TODAY" | "RAND" | "RANDBETWEEN")
    }

    /// Whether the function refuses a logical value as an argument, as
    /// Excel does for the functions that came from its Analysis ToolPak:
    /// `MROUND(TRUE, 1)` is `#VALUE!` where `ROUND(TRUE, 0)` is 1. (Found
    /// by opening an export in Excel; `ISEVEN` and `ISODD`, of the same
    /// family, refuse one themselves.)
    pub fn refuses_logicals(&self) -> bool {
        refuses_logicals(self.name)
    }
}

/// See [`FunctionSpec::refuses_logicals`].
pub fn refuses_logicals(name: &str) -> bool {
    matches!(
        name,
        "MROUND" | "QUOTIENT" | "GCD" | "LCM" | "RANDBETWEEN" | "EDATE" | "EOMONTH"
    )
}

/// A formula function.
///
/// # Contract
/// - `call` receives unevaluated arguments so a function can evaluate lazily
///   (`IF` evaluates one branch) or inspect an argument's shape (`CONVERT`
///   reads a unit literal). The registry has already checked the argument
///   count against `spec().arity`.
/// - `call` must not panic. Bad input is an `Err(EvalError)`.
/// - The result unit must follow the rule the spec documents in `units`.
pub trait FormulaFunction: Send + Sync {
    /// The function's static description.
    fn spec(&self) -> &FunctionSpec;

    /// Evaluate a call.
    fn call(&self, scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError>;
}

/// Signature of a built-in function body.
pub type BuiltinFn = fn(&CallScope<'_>, &[Expr]) -> Result<EvalResult, EvalError>;

/// A function defined by a spec and a plain function pointer.
pub struct Builtin {
    spec: FunctionSpec,
    body: BuiltinFn,
}

impl Builtin {
    /// Pair a spec with its implementation.
    pub const fn new(spec: FunctionSpec, body: BuiltinFn) -> Self {
        Self { spec, body }
    }
}

impl FormulaFunction for Builtin {
    fn spec(&self) -> &FunctionSpec {
        &self.spec
    }

    fn call(&self, scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
        (self.body)(scope, args)
    }
}

/// What a function body can do: evaluate arguments, expand ranges, convert
/// units and read cells. It hides the evaluator behind a narrow interface.
pub struct CallScope<'e> {
    evaluator: &'e Evaluator<'e>,
    name: &'e str,
}

impl<'e> CallScope<'e> {
    pub(super) fn new(evaluator: &'e Evaluator<'e>, name: &'e str) -> Self {
        Self { evaluator, name }
    }

    /// Canonical name of the function being called (for error messages).
    pub fn name(&self) -> &str {
        self.name
    }

    /// The unit library.
    pub fn library(&self) -> &UnitLibrary {
        self.evaluator.library()
    }

    /// Unit-aware arithmetic.
    pub fn arithmetic(&self) -> Arithmetic<'_> {
        self.evaluator.arithmetic()
    }

    /// The source of cell values.
    pub fn context(&self) -> &dyn EvalContext {
        self.evaluator.context()
    }

    /// Evaluate one argument to a single value.
    pub fn eval(&self, expr: &Expr) -> Result<EvalResult, EvalError> {
        self.evaluator.eval(expr)
    }

    /// Evaluate one argument and require a number. A boolean is read as
    /// the dimensionless number 1 or 0, as Excel reads a logical value
    /// given to a function that wants a number.
    pub fn number(&self, expr: &Expr) -> Result<EvalResult, EvalError> {
        let value = self.eval(expr)?.into_numeric();
        value.require_number(self.name)?;
        Ok(value)
    }

    /// Evaluate one argument and require a number with no unit.
    pub fn dimensionless(&self, expr: &Expr, what: &str) -> Result<f64, EvalError> {
        let value = self.number(expr)?;
        if !value.unit.is_dimensionless() {
            return Err(EvalError::InvalidOperation(format!(
                "{} must be dimensionless, got: {}",
                what, value.unit
            )));
        }
        value.require_number(self.name)
    }

    /// The rectangle a range argument spans, with the sheet it names when
    /// it is a range on another sheet (`Sheet2!A1:B3`), or `None` for any
    /// other argument.
    fn range_of(expr: &Expr) -> Result<Option<(Option<&str>, CellRange)>, EvalError> {
        let (sheet, start, end) = match expr {
            Expr::Range { start, end } => (None, start, end),
            Expr::SheetRef { sheet, reference } => match reference.as_ref() {
                Expr::Range { start, end } => (Some(sheet.as_str()), start, end),
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let corner = |e: &Expr| match e {
            Expr::CellRef { col, row } => Ok(CellAddr::new(col.clone(), *row)),
            _ => Err(EvalError::InvalidOperation(
                "Range must use cell references".to_string(),
            )),
        };
        CellRange::new(&corner(start)?, &corner(end)?)
            .map(|range| Some((sheet, range)))
            .map_err(|e| EvalError::InvalidOperation(e.to_string()))
    }

    /// The occupied cells of a rectangle, on the formula's sheet or on the
    /// named one.
    fn read_range(
        &self,
        sheet: Option<&str>,
        range: &CellRange,
    ) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        match sheet {
            None => self.context().range(range),
            Some(sheet) => self.context().sheet_range(sheet, range),
        }
    }

    /// The stored content of a single cell reference (`A1` or
    /// `Sheet2!A1`), or `None` for any other argument.
    fn referenced_cell(&self, expr: &Expr) -> Result<Option<CellContent>, EvalError> {
        match expr {
            Expr::CellRef { col, row } => self
                .context()
                .cell(&CellAddr::new(col.clone(), *row))
                .map(Some),
            Expr::SheetRef { sheet, reference } => match reference.as_ref() {
                Expr::CellRef { col, row } => self
                    .context()
                    .sheet_cell(sheet, &CellAddr::new(col.clone(), *row))
                    .map(Some),
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// The cells of a range argument that hold something, in row-major
    /// order (see [`EvalContext::range`]); `None` for any other argument.
    /// Addresses not listed are blank. The cost follows the cells listed,
    /// not the rectangle's area.
    pub fn range_cells(
        &self,
        expr: &Expr,
    ) -> Result<Option<Vec<(CellAddr, CellContent)>>, EvalError> {
        match Self::range_of(expr)? {
            Some((sheet, range)) => self.read_range(sheet, &range).map(Some),
            None => Ok(None),
        }
    }

    /// Evaluate one argument as display text (numbers are formatted, with
    /// their unit when they have one).
    pub fn text(&self, expr: &Expr) -> Result<String, EvalError> {
        Ok(self.eval(expr)?.to_display_text())
    }

    /// Evaluate one argument as a whole number with no unit.
    pub fn integer(&self, expr: &Expr, what: &str) -> Result<i64, EvalError> {
        let value = self.dimensionless(expr, what)?;
        if !value.is_finite() || value.fract() != 0.0 {
            return Err(EvalError::InvalidOperation(format!(
                "{} must be a whole number, got: {}",
                what, value
            )));
        }
        Ok(value as i64)
    }

    /// Whether an argument is a reference to a blank cell.
    pub fn is_blank(&self, expr: &Expr) -> Result<bool, EvalError> {
        Ok(self
            .referenced_cell(expr)?
            .is_some_and(|content| content.is_blank()))
    }

    /// An argument as a grid: the cells of a range, or a 1 x 1 grid holding
    /// the value of any other expression (blank for a blank cell reference).
    ///
    /// A range's grid is sparse (see [`Grid`]): building it costs the cells
    /// the range holds, not its area.
    pub fn grid(&self, expr: &Expr) -> Result<Grid, EvalError> {
        if let Some((sheet, range)) = Self::range_of(expr)? {
            let too_large = || {
                EvalError::InvalidOperation(format!(
                    "{}: the range has too many cells to address",
                    self.name
                ))
            };
            range.area().ok_or_else(too_large)?;
            let (top, left) = (range.first_row(), range.first_col());
            let mut cells = Vec::new();
            for (addr, content) in self.read_range(sheet, &range)? {
                let col = addr
                    .col_number()
                    .map_err(|e| EvalError::InvalidOperation(e.to_string()))?;
                if !range.contains_position(addr.row, col) {
                    return Err(EvalError::InvalidOperation(format!(
                        "{}: the context returned {} for a range that does not contain it",
                        self.name, addr
                    )));
                }
                cells.push((addr.row - top, col - left, content));
            }
            return Grid::sparse(range.width(), range.height(), cells).ok_or_else(too_large);
        }
        // A single cell reference is read as it is stored, so a failed or
        // blank cell reaches the function as content rather than as an error.
        if let Some(content) = self.referenced_cell(expr)? {
            let content = match content {
                CellContent::Missing => CellContent::Empty,
                other => other,
            };
            return Ok(Grid::single(content));
        }
        Ok(Grid::single(self.eval(expr)?.into()))
    }

    /// Every argument as a grid (see [`CallScope::grid`]): the cells each
    /// covers, blanks, text and errors included. A non-range argument is a
    /// 1 x 1 grid holding its evaluated value. Blanks inside a range are not
    /// materialised: count them as `grid.len()` minus the grid's entries.
    pub fn grids(&self, args: &[Expr]) -> Result<Vec<Grid>, EvalError> {
        args.iter().map(|arg| self.grid(arg)).collect()
    }

    /// The current local date and time, from the evaluation context.
    pub fn now(&self) -> chrono::NaiveDateTime {
        self.context().now()
    }

    /// Flatten arguments into values, as Excel's aggregates (`SUM`,
    /// `AVERAGE`, `MAX`, ...) read them. A range contributes its numeric
    /// cells (blank, text, boolean and error cells are skipped). A reference
    /// to a single cell holding a boolean is skipped too, as Excel skips
    /// logical values in references. Any other argument is evaluated and
    /// contributes its value, a boolean as the number 1 or 0 (Excel counts
    /// a logical value typed directly as an argument).
    pub fn values(&self, args: &[Expr]) -> Result<Vec<EvalResult>, EvalError> {
        let mut values = Vec::new();
        for arg in args {
            match self.range_cells(arg)? {
                Some(cells) => values.extend(cells.into_iter().filter_map(|(_, c)| c.as_number())),
                None => {
                    if matches!(self.referenced_cell(arg), Ok(Some(CellContent::Boolean(_)))) {
                        continue;
                    }
                    values.push(self.eval(arg)?.into_numeric());
                }
            }
        }
        Ok(values)
    }

    /// Whether an argument is a reference (a range, or a single cell on
    /// this sheet or another), as opposed to a value computed in the
    /// formula. Excel treats logical values differently in the two.
    pub fn is_reference(&self, expr: &Expr) -> bool {
        match expr {
            Expr::CellRef { .. } | Expr::Range { .. } => true,
            Expr::SheetRef { reference, .. } => {
                matches!(
                    reference.as_ref(),
                    Expr::CellRef { .. } | Expr::Range { .. }
                )
            }
            _ => false,
        }
    }

    /// Flatten arguments into numbers expressed in the first value's unit.
    pub fn numbers(&self, args: &[Expr]) -> Result<(Vec<f64>, Unit), EvalError> {
        let values = self.values(args)?;
        self.arithmetic().align_all(&values, self.name)
    }

    /// Flatten arguments into numbers and require at least `min` of them.
    pub fn numbers_at_least(
        &self,
        args: &[Expr],
        min: usize,
    ) -> Result<(Vec<f64>, Unit), EvalError> {
        let (numbers, unit) = self.numbers(args)?;
        if numbers.len() < min {
            return Err(EvalError::InvalidOperation(format!(
                "{} requires at least {} value{}",
                self.name,
                min,
                if min == 1 { "" } else { "s" }
            )));
        }
        Ok((numbers, unit))
    }
}

/// The set of functions a formula can call, looked up by name.
#[derive(Clone, Default)]
pub struct FunctionRegistry {
    functions: Vec<Arc<dyn FormulaFunction>>,
    by_name: HashMap<String, usize>,
}

impl FunctionRegistry {
    /// A registry with no functions.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The shared registry of built-in functions.
    pub fn standard() -> &'static FunctionRegistry {
        static STANDARD: OnceLock<FunctionRegistry> = OnceLock::new();
        STANDARD.get_or_init(|| {
            let mut registry = FunctionRegistry::empty();
            aggregate::register(&mut registry);
            math::register(&mut registry);
            statistical::register(&mut registry);
            logical::register(&mut registry);
            unit_functions::register(&mut registry);
            conditional::register(&mut registry);
            information::register(&mut registry);
            text::register(&mut registry);
            lookup::register(&mut registry);
            financial::register(&mut registry);
            datetime::register(&mut registry);
            registry
        })
    }

    /// Add a function under its name and aliases.
    ///
    /// # Panics
    /// Panics if a name or alias is already registered: two functions
    /// answering to one name is a programming error, caught at start-up.
    pub fn register(&mut self, function: impl FormulaFunction + 'static) {
        let index = self.functions.len();
        let spec = *function.spec();
        for name in std::iter::once(spec.name).chain(spec.aliases.iter().copied()) {
            let previous = self.by_name.insert(name.to_uppercase(), index);
            assert!(
                previous.is_none(),
                "formula function name registered twice: {}",
                name
            );
        }
        self.functions.push(Arc::new(function));
    }

    /// Add a built-in from its spec and body.
    pub fn builtin(&mut self, spec: FunctionSpec, body: BuiltinFn) {
        self.register(Builtin::new(spec, body));
    }

    /// Look a function up by name or alias, ignoring case.
    pub fn get(&self, name: &str) -> Option<&dyn FormulaFunction> {
        self.by_name
            .get(&name.to_uppercase())
            .map(|&index| self.functions[index].as_ref())
    }

    /// Whether a function answers to this name.
    pub fn contains(&self, name: &str) -> bool {
        self.by_name.contains_key(&name.to_uppercase())
    }

    /// Specs of every function, sorted by category then name.
    pub fn specs(&self) -> Vec<&FunctionSpec> {
        let mut specs: Vec<&FunctionSpec> = self.functions.iter().map(|f| f.spec()).collect();
        specs.sort_by_key(|s| (s.category, s.name));
        specs
    }

    /// Number of distinct functions (aliases not counted).
    pub fn len(&self) -> usize {
        self.functions.len()
    }

    /// Whether the registry has no functions.
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Check the argument count and run the function.
    pub(super) fn call(
        &self,
        evaluator: &Evaluator<'_>,
        name: &str,
        args: &[Expr],
    ) -> Result<EvalResult, EvalError> {
        let function = self
            .get(name)
            .ok_or_else(|| EvalError::FunctionNotImplemented(name.to_string()))?;
        let spec = function.spec();
        if !spec.arity.accepts(args.len()) {
            return Err(EvalError::InvalidOperation(format!(
                "{} requires {}: {} (got {})",
                spec.name,
                spec.arity.describe(),
                spec.signature,
                args.len()
            )));
        }
        let scope = CallScope::new(evaluator, spec.name);
        if spec.refuses_logicals() {
            for arg in args {
                let is_range = matches!(arg, Expr::Range { .. })
                    || matches!(arg, Expr::SheetRef { reference, .. } if matches!(**reference, Expr::Range { .. }));
                if !is_range && scope.eval(arg).is_ok_and(|value| value.is_boolean()) {
                    return Err(EvalError::InvalidOperation(format!(
                        "{} does not accept TRUE or FALSE",
                        spec.name
                    )));
                }
            }
        }
        function.call(&scope, args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arity_accepts_the_documented_counts() {
        assert!(Arity::Exact(2).accepts(2));
        assert!(!Arity::Exact(2).accepts(3));
        assert!(Arity::Between(1, 2).accepts(1));
        assert!(!Arity::Between(1, 2).accepts(0));
        assert!(Arity::AtLeast(1).accepts(9));
        assert!(!Arity::AtLeast(1).accepts(0));
        assert!(Arity::Any.accepts(0));
    }

    #[test]
    fn standard_registry_resolves_names_and_aliases_ignoring_case() {
        let registry = FunctionRegistry::standard();
        assert_eq!(registry.get("sum").unwrap().spec().name, "SUM");
        assert_eq!(registry.get("CEIL").unwrap().spec().name, "CEILING");
        assert!(registry.get("NO_SUCH_FUNCTION").is_none());
    }

    #[test]
    fn every_spec_is_complete() {
        for spec in FunctionRegistry::standard().specs() {
            assert_eq!(spec.name, spec.name.to_uppercase(), "{}", spec.name);
            assert!(spec.signature.starts_with(spec.name), "{}", spec.name);
            assert!(!spec.summary.is_empty(), "{}", spec.name);
            assert!(!spec.units.is_empty(), "{}", spec.name);
        }
    }
}
