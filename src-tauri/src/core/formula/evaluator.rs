//! The formula evaluator.
//!
//! One evaluator serves every caller. What differs between evaluating a bare
//! formula and evaluating a cell in a sheet is only the [`EvalContext`] that
//! supplies cell values, and (optionally) the [`FunctionRegistry`] in use.

use super::arithmetic::{Arithmetic, WarningSink};
use super::ast::Expr;
use super::context::{CellContent, EvalContext, NoContext};
use super::functions::FunctionRegistry;
use crate::core::address::CellAddr;
use crate::core::units::{parse_unit, LibraryRates, RateSource, UnitLibrary};
use std::cell::Cell;
use std::cmp::Ordering;

pub use super::value::{EvalError, EvalResult, EvalValue};
// The unit algebra used to live in this module; keep the old paths working.
pub use crate::core::units::algebra::{
    build_unit_from_dimensions, build_unit_from_symbols, cancel_and_convert_units,
    divide_units_with_cancellation, extract_dimensions, extract_unit_symbols,
    multiply_units_with_cancellation, transform_unit_exponents,
};

static NO_CONTEXT: NoContext = NoContext;

/// Evaluates formula ASTs to `(value, unit)` results.
pub struct Evaluator<'a> {
    library: &'a UnitLibrary,
    /// Currency rates for conversions (the workbook's, or the library's).
    rates: &'a dyn RateSource,
    context: &'a dyn EvalContext,
    functions: &'a FunctionRegistry,
    /// Warnings raised by fail-soft operations during the current evaluation.
    warnings: WarningSink,
    /// Nesting depth of `eval`, so warnings are attached once, at the top.
    depth: Cell<usize>,
}

impl<'a> Evaluator<'a> {
    /// An evaluator for formulas that contain no cell or named references.
    pub fn new(library: &'a UnitLibrary) -> Self {
        Self::with_context(library, &NO_CONTEXT)
    }

    /// An evaluator that resolves references through `context`.
    pub fn with_context(library: &'a UnitLibrary, context: &'a dyn EvalContext) -> Self {
        Self {
            library,
            rates: &LibraryRates,
            context,
            functions: FunctionRegistry::standard(),
            warnings: WarningSink::default(),
            depth: Cell::new(0),
        }
    }

    /// Replace the function registry (the standard built-ins by default).
    pub fn with_functions(mut self, functions: &'a FunctionRegistry) -> Self {
        self.functions = functions;
        self
    }

    /// Convert currencies at `rates` (a workbook's unit preferences) instead
    /// of the unit library's fixed rates. A currency `rates` has no rate for
    /// still uses the library's. Every conversion a formula makes follows
    /// them: `+`, `-`, comparisons, aggregates, `CONVERT` and the factor
    /// cancelling units applies.
    pub fn with_rates(mut self, rates: &'a dyn RateSource) -> Self {
        self.rates = rates;
        self
    }

    /// The unit library in use.
    pub fn library(&self) -> &'a UnitLibrary {
        self.library
    }

    /// The currency rates in use.
    pub fn rates(&self) -> &'a dyn RateSource {
        self.rates
    }

    /// The source of cell values.
    pub fn context(&self) -> &'a dyn EvalContext {
        self.context
    }

    /// Unit-aware arithmetic bound to this evaluator's library and currency
    /// rates. Warnings it raises are attached to the result of the outermost
    /// [`Evaluator::eval`].
    pub fn arithmetic(&self) -> Arithmetic<'_> {
        Arithmetic::with_rates(self.library, self.rates).recording(&self.warnings)
    }

    /// Evaluate an expression to a single value.
    ///
    /// Fail-soft operations anywhere in the expression (see
    /// [`Arithmetic`]) surface as [`EvalResult::warning`] on the value
    /// returned by the outermost call.
    pub fn eval(&self, expr: &Expr) -> Result<EvalResult, EvalError> {
        let depth = self.depth.get();
        self.depth.set(depth + 1);
        let result = self.eval_node(expr);
        self.depth.set(depth);
        if depth > 0 {
            return result;
        }

        let warnings = std::mem::take(&mut *self.warnings.borrow_mut());
        result.map(|mut value| {
            if !warnings.is_empty() {
                value.warning = Some(warnings.join(" "));
            }
            value
        })
    }

    fn eval_node(&self, expr: &Expr) -> Result<EvalResult, EvalError> {
        let arithmetic = self.arithmetic();
        match expr {
            Expr::Number(n) => Ok(EvalResult::scalar(*n)),

            Expr::NumberWithUnit { value, unit } => {
                let unit = parse_unit(unit, self.library)
                    .map_err(|_| EvalError::UnknownUnit(unit.clone()))?;
                Ok(EvalResult::new(*value, unit))
            }

            Expr::String(s) => Ok(EvalResult::text(s.clone())),

            Expr::Boolean(b) => Ok(EvalResult::boolean(*b)),

            Expr::RefError => Err(EvalError::CellNotFound(
                "a row or column this formula referred to was deleted".to_string(),
            )),

            // A referenced number keeps its cell's display format.
            Expr::CellRef { col, row } => {
                let addr = CellAddr::new(col.clone(), *row);
                self.eval_cell(self.context.cell(&addr)?, &addr.to_string())
                    .map(|value| value.with_format(self.context.cell_format(&addr)))
            }

            Expr::SheetRef { sheet, reference } => match reference.as_ref() {
                Expr::CellRef { col, row } => {
                    let addr = CellAddr::new(col.clone(), *row);
                    let label = format!("{}!{}", super::ast::quote_sheet_name(sheet), addr);
                    self.eval_cell(self.context.sheet_cell(sheet, &addr)?, &label)
                        .map(|value| {
                            value.with_format(self.context.sheet_cell_format(sheet, &addr))
                        })
                }
                Expr::Range { .. } => Err(EvalError::InvalidOperation(
                    "Ranges can only be used in functions".to_string(),
                )),
                _ => Err(EvalError::InvalidOperation(format!(
                    "a reference to sheet '{}' must name a cell or a range",
                    sheet
                ))),
            },

            Expr::NamedRef { name } => self.context.named(name),

            Expr::Range { .. } => Err(EvalError::InvalidOperation(
                "Ranges can only be used in functions".to_string(),
            )),

            Expr::Add(l, r) => arithmetic.add(&self.eval(l)?, &self.eval(r)?),
            Expr::Subtract(l, r) => arithmetic.subtract(&self.eval(l)?, &self.eval(r)?),
            Expr::Multiply(l, r) => arithmetic.multiply(&self.eval(l)?, &self.eval(r)?),
            Expr::Divide(l, r) => arithmetic.divide(&self.eval(l)?, &self.eval(r)?),
            Expr::Power(l, r) => arithmetic.power(&self.eval(l)?, &self.eval(r)?),
            Expr::Concat(l, r) => Ok(arithmetic.concat(&self.eval(l)?, &self.eval(r)?)),
            Expr::Negate(e) => arithmetic.negate(&self.eval(e)?),

            Expr::GreaterThan(l, r) => self.compare(l, r, |o| o == Some(Ordering::Greater)),
            Expr::LessThan(l, r) => self.compare(l, r, |o| o == Some(Ordering::Less)),
            Expr::GreaterOrEqual(l, r) => self.compare(l, r, |o| {
                matches!(o, Some(Ordering::Greater | Ordering::Equal))
            }),
            Expr::LessOrEqual(l, r) => self.compare(l, r, |o| {
                matches!(o, Some(Ordering::Less | Ordering::Equal))
            }),
            Expr::Equal(l, r) => self.compare(l, r, |o| o == Some(Ordering::Equal)),
            Expr::NotEqual(l, r) => self.compare(l, r, |o| o != Some(Ordering::Equal)),

            // The logical nodes mean exactly what the functions they print as
            // mean (`AND(l, r)`, ...), so a printed formula keeps its value.
            Expr::And(l, r) => self
                .functions
                .call(self, "AND", &[(**l).clone(), (**r).clone()]),
            Expr::Or(l, r) => self
                .functions
                .call(self, "OR", &[(**l).clone(), (**r).clone()]),
            Expr::Not(e) => self.functions.call(self, "NOT", &[(**e).clone()]),

            Expr::Function { name, args } => self.functions.call(self, name, args),
        }
    }

    /// Value of a single referenced cell, given its content and how to name
    /// it in messages (`A1`, `Sheet2!A1`). Blank and failed cells are
    /// errors: a formula cannot compute with a value that is not there.
    fn eval_cell(&self, content: CellContent, addr: &str) -> Result<EvalResult, EvalError> {
        match content {
            CellContent::Number(n, unit) => Ok(EvalResult::new(n, unit)),
            CellContent::Text(text) => Ok(EvalResult::text(text)),
            CellContent::Boolean(b) => Ok(EvalResult::boolean(b)),
            CellContent::Missing => Err(EvalError::CellNotFound(addr.to_string())),
            CellContent::Empty => Err(EvalError::InvalidOperation(format!(
                "Cell {} is empty",
                addr
            ))),
            // A reference to a failed cell fails the same way, so `#N/A`,
            // `#DIV/0!`, `#REF!` and `#NAME?` travel as they do in Excel.
            CellContent::Error(e) => Err(match EvalError::from_cell_error(&e) {
                EvalError::InvalidOperation(_) => {
                    EvalError::InvalidOperation(format!("Cell {} has error: {}", addr, e))
                }
                same_kind => same_kind,
            }),
        }
    }

    fn compare(
        &self,
        left: &Expr,
        right: &Expr,
        test: fn(Option<Ordering>) -> bool,
    ) -> Result<EvalResult, EvalError> {
        let ordering = self
            .arithmetic()
            .compare(&self.eval(left)?, &self.eval(right)?)?;
        Ok(EvalResult::boolean(test(ordering)))
    }
}

#[cfg(test)]
#[path = "evaluator_tests.rs"]
mod tests;
