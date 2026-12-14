//! Formula parsing and evaluation.
//!
//! - [`ast`] and [`parser`]: formula text to an [`Expr`] tree.
//! - [`value`]: what evaluation produces ([`EvalResult`]) or fails with
//!   ([`EvalError`]).
//! - [`context`]: the [`EvalContext`] trait, the evaluator's only view of
//!   cells and names.
//! - [`arithmetic`]: the unit-aware meaning of `+ - * /` and comparison.
//! - [`functions`]: the [`FormulaFunction`] contract and the registry of
//!   built-in functions.
//! - [`evaluator`]: walks an `Expr` using the pieces above.
//! - [`rewrite`]: adjusts references when rows or columns move.

pub(crate) mod arithmetic;
pub(crate) mod ast;
pub(crate) mod context;
pub mod evaluator;
pub mod functions;
pub(crate) mod parser;
pub mod rewrite;
pub(crate) mod value;

pub use arithmetic::{formula_converter, Arithmetic};
pub use ast::Expr;
pub use context::{CellContent, EvalContext, Grid, NoContext};
pub use evaluator::Evaluator;
pub use functions::{
    Arity, CallScope, Category, ExcelExport, FormulaFunction, FunctionRegistry, FunctionSpec,
};
pub use parser::{parse_formula, ParseError};
pub use value::{EvalError, EvalResult, EvalValue, NumberFormat};
