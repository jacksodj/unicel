//! The plain-number evaluator: what Excel computes from an exported formula.
//!
//! Excel sees only raw numbers. This module models that by evaluating the
//! generated Excel formula text with Unicel's own parser and [`Evaluator`]
//! over a context in which every exported cell is a dimensionless number,
//! text or blank, addressed by its Excel position (unit columns included,
//! as the text Excel sees there), and the `Conversions` names resolve to
//! their factors. With no units anywhere, Unicel's functions follow Excel's
//! semantics, so agreement with Unicel's own value means the exported
//! formula is faithful.
//!
//! The formula text must stay inside the syntax both Excel and Unicel's
//! grammar accept; a formula this module cannot parse fails the check.

use super::conversions::ConversionEntry;
use super::plan::{ExportPlan, ExportValue};
use crate::core::address::{column_to_number, CellAddr};
use crate::core::formula::ast::sheet_names_match;
use crate::core::formula::{
    parse_formula, CallScope, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
    ExcelExport, Expr, FormulaFunction, FunctionRegistry, FunctionSpec,
};
use crate::core::units::{Unit, UnitLibrary};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

/// Why a formula could not be evaluated as Excel would.
#[derive(Debug)]
pub enum PlainError {
    /// The text is not a formula both Excel and Unicel's grammar accept.
    Parse(String),
    /// The formula evaluated to an error (as it would in Excel).
    Eval(EvalError),
}

impl fmt::Display for PlainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlainError::Parse(e) => write!(f, "cannot evaluate the Excel formula: {e}"),
            PlainError::Eval(e) => write!(f, "{} ({e})", e.excel_code()),
        }
    }
}

/// The exported cell values, as Excel sees them, by Excel position.
#[derive(Debug, Default, Clone)]
pub struct PlainWorkbook {
    /// Per sheet: (1-based Excel column, row) to content.
    sheets: Vec<HashMap<(usize, usize), CellContent>>,
    /// The sheets' names, in the same order.
    sheet_names: Vec<String>,
    /// Defined names of the workbook's own named ranges.
    names: HashMap<String, (usize, (usize, usize))>,
}

impl PlainWorkbook {
    /// The values a plan writes. Formula cells hold Unicel's value, which is
    /// what a faithful formula computes in Excel.
    pub fn from_plan(plan: &ExportPlan) -> Self {
        let mut workbook = PlainWorkbook::default();
        for sheet in &plan.sheets {
            let mut cells = HashMap::new();
            for cell in &sheet.cells {
                let col = cell.excel_col as usize + 1;
                let row = cell.excel_row as usize + 1;
                let content = match &cell.value {
                    ExportValue::Empty => CellContent::Empty,
                    ExportValue::Number(n) => CellContent::Number(*n, Unit::dimensionless()),
                    ExportValue::Text(t) => CellContent::Text(t.clone()),
                    ExportValue::Boolean(b) => CellContent::Boolean(*b),
                    ExportValue::Error { code, .. } => CellContent::Error(code.clone()),
                };
                cells.insert((col, row), content);
                if !cell.unit.is_empty() {
                    cells.insert((col + 1, row), CellContent::Text(cell.unit.clone()));
                }
            }
            workbook.sheets.push(cells);
            workbook.sheet_names.push(sheet.name.clone());
        }
        for name in &plan.defined_names {
            workbook.names.insert(
                name.name.clone(),
                (
                    name.sheet_index,
                    (name.excel_col as usize + 1, name.excel_row),
                ),
            );
        }
        workbook
    }

    fn content(&self, sheet: usize, col: usize, row: usize) -> CellContent {
        self.sheets
            .get(sheet)
            .and_then(|cells| cells.get(&(col, row)))
            .cloned()
            .unwrap_or(CellContent::Missing)
    }

    /// The index of the sheet a reference names, matched ignoring case as
    /// Excel does.
    fn sheet_index(&self, name: &str) -> Result<usize, EvalError> {
        self.sheet_names
            .iter()
            .position(|sheet| sheet_names_match(sheet, name))
            .ok_or_else(|| EvalError::CellNotFound(format!("there is no sheet named '{name}'")))
    }
}

struct PlainContext<'a> {
    workbook: &'a PlainWorkbook,
    conversions: &'a [ConversionEntry],
    sheet: usize,
}

impl EvalContext for PlainContext<'_> {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        let col =
            column_to_number(&addr.col).map_err(|e| EvalError::InvalidOperation(e.to_string()))?;
        Ok(self.workbook.content(self.sheet, col, addr.row))
    }

    /// `Data!C3` and `'My Sheet'!C3:E9` read the named sheet's exported
    /// cells (blank where nothing was exported).
    fn sheet_cell(&self, sheet: &str, addr: &CellAddr) -> Result<CellContent, EvalError> {
        let sheet = self.workbook.sheet_index(sheet)?;
        let col =
            column_to_number(&addr.col).map_err(|e| EvalError::InvalidOperation(e.to_string()))?;
        Ok(self.workbook.content(sheet, col, addr.row))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        if let Some(value) = conversion_value(self.conversions, name) {
            return Ok(EvalResult::scalar(value));
        }
        let Some((sheet, (col, row))) = self.workbook.names.get(name) else {
            return Err(EvalError::NamedRefNotFound(name.to_string()));
        };
        match self.workbook.content(*sheet, *col, *row) {
            CellContent::Number(n, _) => Ok(EvalResult::scalar(n)),
            CellContent::Text(t) => Ok(EvalResult::text(t)),
            CellContent::Boolean(b) => Ok(EvalResult::boolean(b)),
            CellContent::Error(e) => Err(EvalError::InvalidOperation(e)),
            CellContent::Missing | CellContent::Empty => Err(EvalError::NamedRefNotFound(format!(
                "{name} refers to a blank cell"
            ))),
        }
    }
}

/// The value of a `Conversions` defined name.
fn conversion_value(entries: &[ConversionEntry], name: &str) -> Option<f64> {
    entries.iter().find_map(|e| {
        if name == e.multiplier_name() {
            Some(e.multiplier)
        } else if e.has_offset() && name == e.offset_name() {
            Some(e.offset)
        } else {
            None
        }
    })
}

/// Evaluate an Excel formula (with or without the leading `=`) on sheet
/// `sheet` of the exported workbook, as Excel would.
pub fn evaluate(
    workbook: &PlainWorkbook,
    conversions: &[ConversionEntry],
    sheet: usize,
    formula: &str,
) -> Result<EvalResult, PlainError> {
    let expr = parse_formula(formula).map_err(|e| PlainError::Parse(e.to_string()))?;
    let mut unit_literal = None;
    expr.walk(&mut |node| {
        if let Expr::NumberWithUnit { value, unit } = node {
            unit_literal = Some(format!("{value}{unit}"));
        }
    });
    if let Some(literal) = unit_literal {
        return Err(PlainError::Parse(format!(
            "{literal} is not valid in an Excel formula"
        )));
    }
    let context = PlainContext {
        workbook,
        conversions,
        sheet,
    };
    Evaluator::with_context(library(), &context)
        .with_functions(plain_registry())
        .eval(&expr)
        .map_err(PlainError::Eval)
}

/// Evaluate an Excel formula against a finished plan. Tests use this to
/// check that every exported formula reproduces Unicel's value.
pub fn evaluate_excel_formula(
    plan: &ExportPlan,
    sheet: usize,
    formula: &str,
) -> Result<EvalResult, PlainError> {
    evaluate(
        &PlainWorkbook::from_plan(plan),
        &plan.conversions,
        sheet,
        formula,
    )
}

fn library() -> &'static UnitLibrary {
    static LIBRARY: OnceLock<UnitLibrary> = OnceLock::new();
    LIBRARY.get_or_init(UnitLibrary::new)
}

/// The standard functions, plus the Excel names the exporter writes:
/// every `Renamed` function under its Excel name, and `INT` (the exporter's
/// spelling of one-argument `FLOOR`) if the registry has none.
pub fn plain_registry() -> &'static FunctionRegistry {
    static REGISTRY: OnceLock<FunctionRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let standard = FunctionRegistry::standard();
        let mut registry = standard.clone();
        for spec in standard.specs() {
            if let ExcelExport::Renamed(excel_name) = spec.excel {
                if let Some(target) = standard.get(spec.name) {
                    if !registry.contains(excel_name) {
                        registry.register(Alias {
                            spec: FunctionSpec {
                                name: excel_name,
                                aliases: &[],
                                ..*spec
                            },
                            target,
                        });
                    }
                }
            }
        }
        if !registry.contains("INT") {
            if let Some(floor) = standard.get("FLOOR") {
                registry.register(Alias {
                    spec: FunctionSpec {
                        name: "INT",
                        aliases: &[],
                        signature: "INT(value)",
                        ..*floor.spec()
                    },
                    target: floor,
                });
            }
        }
        registry
    })
}

/// A function registered under another name.
struct Alias {
    spec: FunctionSpec,
    target: &'static dyn FormulaFunction,
}

impl FormulaFunction for Alias {
    fn spec(&self) -> &FunctionSpec {
        &self.spec
    }

    fn call(&self, scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
        self.target.call(scope, args)
    }
}
