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

pub mod arithmetic;
pub mod ast;
pub mod context;
pub mod evaluator;
pub mod functions;
pub mod parser;
pub mod rewrite;
pub mod value;

pub use arithmetic::Arithmetic;
pub use ast::Expr;
pub use context::{CellContent, EvalContext, Grid, NoContext};
pub use evaluator::Evaluator;
pub use functions::{
    Arity, CallScope, Category, ExcelExport, FormulaFunction, FunctionRegistry, FunctionSpec,
};
pub use parser::{parse_formula, ParseError};
pub use value::{EvalError, EvalResult, EvalValue, NumberFormat};
