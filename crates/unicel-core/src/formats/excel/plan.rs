//! The export plan: everything the xlsx file will contain, decided without
//! I/O, so tests can inspect it.
//!
//! Planning runs in two phases. First every cell gets its Excel position,
//! its value (Unicel's computed value, in the cell's storage unit) and its
//! unit text. Then every formula cell is translated
//! ([`super::translate`]) and the translation is checked: the Excel formula
//! is evaluated with plain numbers over the planned values
//! ([`super::plain`]) and must give Unicel's value. A formula that does not
//! is demoted to its value, with the reason recorded for the metadata
//! sheet. No exported formula can silently disagree with Unicel.

use super::conversions::{ConversionEntry, ConversionTable};
use super::plain::{self, PlainError, PlainWorkbook};
use super::translate::{self, numbers_agree, TranslateContext, Translation};
use crate::core::address::{column_to_number, number_to_column, CellAddr};
use crate::core::cell::{boolean_text, NumberFormat};
use crate::core::cell::{Cell, CellValue};
use crate::core::formula::{parse_formula, EvalResult, EvalValue, Expr, FunctionRegistry};
use crate::core::units::UnitLibrary;
use crate::core::workbook::Workbook;
use std::cell::RefCell;
use std::collections::HashSet;

/// A cell's value as written to Excel.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportValue {
    /// Nothing to write (a formula Unicel has not calculated).
    Empty,
    /// A number in the cell's storage unit.
    Number(f64),
    /// Text.
    Text(String),
    /// A boolean, written as Excel's `TRUE` or `FALSE`.
    Boolean(bool),
    /// An error: the Excel error code and Unicel's message.
    Error { code: String, message: String },
}

/// One exported cell.
#[derive(Debug, Clone)]
pub struct PlannedCell {
    /// The cell's Unicel address.
    pub address: CellAddr,
    /// 0-based Excel row.
    pub excel_row: u32,
    /// 0-based Excel column of the value (the unit text goes one to the right).
    pub excel_col: u16,
    /// The value's Excel A1 reference.
    pub excel_ref: String,
    /// Unicel's value.
    pub value: ExportValue,
    /// The storage unit's text; empty for dimensionless values.
    pub unit: String,
    /// The Unicel formula, for formula cells.
    pub formula: Option<String>,
    /// How a formula cell is exported; `None` for plain values.
    pub translation: Option<Translation>,
    /// A fail-soft warning Unicel shows on the cell.
    pub warning: Option<String>,
    /// How Unicel shows the number (a date or time is written with the
    /// matching Excel number format).
    pub format: NumberFormat,
    /// For a cell exported as a formula: what another spreadsheet
    /// application is known to compute differently from Excel. Written as
    /// a note on the cell and on the metadata sheet.
    pub compatibility: Option<String>,
}

impl PlannedCell {
    /// The Excel formula, if the cell is written as one.
    pub fn excel_formula(&self) -> Option<&str> {
        self.translation.as_ref().and_then(Translation::formula)
    }

    /// Whether the formula calls a volatile function (`NOW`, `RAND`, ...).
    /// Its Excel formula is written as it stands: there is no fixed value
    /// to check it against, and Excel will show its own current value.
    pub fn is_volatile(&self) -> bool {
        let Some(Ok(expr)) = self.formula.as_deref().map(parse_formula) else {
            return false;
        };
        let registry = FunctionRegistry::standard();
        let mut volatile = false;
        expr.walk(&mut |node| {
            if let Expr::Function { name, .. } = node {
                volatile |= registry
                    .get(name)
                    .is_some_and(|function| function.spec().is_volatile());
            }
        });
        volatile
    }

    /// Why a formula cell is written as a value.
    pub fn value_only_reason(&self) -> Option<&str> {
        self.translation
            .as_ref()
            .and_then(Translation::value_only_reason)
    }

    /// The note for the metadata sheet, if the cell needs one.
    pub fn note(&self) -> Option<String> {
        let mut parts = Vec::new();
        match &self.translation {
            Some(Translation::Formula(f)) => parts.push(format!("Excel formula: ={f}")),
            Some(Translation::ValueOnly { reason }) => {
                parts.push(format!("Exported as its value: {reason}"))
            }
            None => {}
        }
        if let ExportValue::Error { message, .. } = &self.value {
            parts.push(format!("Unicel shows an error: {message}"));
        }
        if let Some(compatibility) = &self.compatibility {
            parts.push(format!("Compatibility: {compatibility}"));
        }
        if let Some(warning) = &self.warning {
            parts.push(format!("Warning: {warning}"));
        }
        (!parts.is_empty()).then(|| parts.join(" | "))
    }
}

/// One exported sheet.
#[derive(Debug, Clone)]
pub struct PlannedSheet {
    /// Sheet name.
    pub name: String,
    /// Cells in row, then column order.
    pub cells: Vec<PlannedCell>,
}

impl PlannedSheet {
    /// The cell planned for a Unicel address.
    pub fn cell(&self, address: &str) -> Option<&PlannedCell> {
        let addr = CellAddr::parse(address).ok()?;
        self.cells.iter().find(|c| c.address == addr)
    }
}

/// A workbook named range exported as an Excel defined name.
#[derive(Debug, Clone)]
pub struct DefinedName {
    /// The name.
    pub name: String,
    /// Index of the sheet it points into.
    pub sheet_index: usize,
    /// The Unicel cell it names.
    pub address: CellAddr,
    /// 0-based Excel column of the named value.
    pub excel_col: u16,
    /// 1-based Excel row.
    pub excel_row: usize,
    /// What the name refers to, e.g. `='Sheet1'!$C$5`.
    pub refers_to: String,
}

/// Everything an export writes.
#[derive(Debug, Clone)]
pub struct ExportPlan {
    /// Data sheets, in workbook order.
    pub sheets: Vec<PlannedSheet>,
    /// Conversion factors for the `Conversions` sheet.
    pub conversions: Vec<ConversionEntry>,
    /// Named ranges exported as defined names.
    pub defined_names: Vec<DefinedName>,
    /// Named ranges that could not be exported, with the reason.
    pub skipped_names: Vec<(String, String)>,
}

impl ExportPlan {
    /// Every formula cell, with its sheet index.
    pub fn formula_cells(&self) -> impl Iterator<Item = (usize, &PlannedCell)> {
        self.sheets.iter().enumerate().flat_map(|(i, sheet)| {
            sheet
                .cells
                .iter()
                .filter(|c| c.translation.is_some())
                .map(move |c| (i, c))
        })
    }
}

/// Plan the export of a workbook.
pub fn plan_export(workbook: &Workbook) -> ExportPlan {
    let library = UnitLibrary::new();

    // Named ranges become defined names when Excel accepts the name.
    let mut named_ranges = workbook.list_named_ranges();
    named_ranges.sort_by(|a, b| a.0.cmp(&b.0));
    let mut defined_names = Vec::new();
    let mut skipped_names = Vec::new();
    for (name, sheet_index, address) in named_ranges {
        let target = workbook.get_sheet(sheet_index).and_then(|sheet| {
            let col = column_to_number(&address.col).ok()?;
            let letters = number_to_column(2 * col - 1).ok()?;
            Some((sheet.name().to_string(), letters, col))
        });
        match (excel_name_problem(&name), target) {
            (None, Some((sheet_name, letters, col))) => defined_names.push(DefinedName {
                refers_to: format!(
                    "='{}'!${}${}",
                    sheet_name.replace('\'', "''"),
                    letters,
                    address.row
                ),
                excel_col: (2 * col - 2) as u16,
                excel_row: address.row,
                name,
                sheet_index,
                address,
            }),
            (Some(problem), _) => skipped_names.push((name, problem)),
            (None, None) => skipped_names.push((name, "its cell is not valid".to_string())),
        }
    }

    // Phase 1: positions and values.
    let mut plan = ExportPlan {
        sheets: Vec::new(),
        conversions: Vec::new(),
        defined_names,
        skipped_names,
    };
    for index in 0..workbook.sheet_count() {
        let Some(sheet) = workbook.get_sheet(index) else {
            continue;
        };
        let mut addresses: Vec<(usize, usize, CellAddr)> = sheet
            .cell_addresses()
            .into_iter()
            .filter_map(|a| Some((a.row, column_to_number(&a.col).ok()?, a)))
            .collect();
        addresses.sort();
        let cells = addresses
            .into_iter()
            .filter_map(|(row, col, address)| {
                let cell = sheet.get(&address)?;
                plan_cell(workbook, index, address, row, col, cell)
            })
            .collect();
        plan.sheets.push(PlannedSheet {
            name: sheet.name().to_string(),
            cells,
        });
    }

    // Phase 2: translate and check every formula.
    let values = PlainWorkbook::from_plan(&plan);
    let names: HashSet<String> = plan.defined_names.iter().map(|n| n.name.clone()).collect();
    let reserved = workbook.list_named_ranges().into_iter().map(|(n, ..)| n);
    let conversions = RefCell::new(ConversionTable::new(reserved));
    for (index, planned) in plan.sheets.iter_mut().enumerate() {
        for cell in planned.cells.iter_mut() {
            let volatile = cell.is_volatile();
            let Some(formula) = &cell.formula else {
                continue;
            };
            let snapshot = conversions.borrow().clone();
            let plain_eval =
                |text: &str| plain::evaluate(&values, conversions.borrow().entries(), index, text);
            let ctx = TranslateContext {
                workbook,
                sheet_index: index,
                defined_names: &names,
                library: &library,
                registry: FunctionRegistry::standard(),
                conversions: &conversions,
                plain: Some(&plain_eval),
            };
            let translation = match parse_formula(formula) {
                Ok(expr) => translate::translate(&expr, &ctx),
                Err(e) => Translation::ValueOnly {
                    reason: format!("the formula does not parse: {e}"),
                },
            };
            let translation = match translation {
                // Nothing fixed to compare a clock or a random number with.
                Translation::Formula(f) if volatile => Translation::Formula(f),
                Translation::Formula(f) => {
                    let outcome = plain_eval(&f);
                    match fidelity(&cell.value, &outcome) {
                        Ok(()) => Translation::Formula(f),
                        Err(problem) => Translation::ValueOnly {
                            reason: format!("fidelity check failed: ={f} {problem}"),
                        },
                    }
                }
                other => other,
            };
            if translation.formula().is_none() {
                // Factors registered for a formula that is not written stay out.
                *conversions.borrow_mut() = snapshot;
            } else if let Ok(expr) = parse_formula(formula) {
                cell.compatibility = translate::compatibility_note(&expr, &ctx);
            }
            cell.translation = Some(translation);
        }
    }
    plan.conversions = conversions.into_inner().into_entries();
    plan
}

/// Phase-1 plan of one cell, `None` for cells with nothing to export.
fn plan_cell(
    workbook: &Workbook,
    sheet_index: usize,
    address: CellAddr,
    row: usize,
    col: usize,
    cell: &Cell,
) -> Option<PlannedCell> {
    let value = match cell.value() {
        CellValue::Empty => ExportValue::Empty,
        CellValue::Number(n) if n.is_finite() => ExportValue::Number(*n),
        CellValue::Number(_) => ExportValue::Error {
            code: "#NUM!".to_string(),
            message: "the result is not a finite number".to_string(),
        },
        CellValue::Text(t) => ExportValue::Text(t.clone()),
        CellValue::Boolean(b) => ExportValue::Boolean(*b),
        CellValue::Error(message) => ExportValue::Error {
            code: error_code(workbook, sheet_index, cell.formula()),
            message: message.clone(),
        },
    };
    if value == ExportValue::Empty && cell.formula().is_none() {
        return None;
    }
    let unit = match value {
        ExportValue::Number(_) => {
            let unit = cell.storage_unit().canonical();
            if unit == "1" {
                String::new()
            } else {
                unit.to_string()
            }
        }
        _ => String::new(),
    };
    // Only a plain serial is shown as a date in Excel.
    let format = match &value {
        ExportValue::Number(_) if cell.storage_unit().is_dimensionless() => cell.format(),
        _ => NumberFormat::General,
    };
    let excel_col = u16::try_from(2 * col - 2).ok()?;
    let excel_ref = translate::excel_ref(&address.col, row)?;
    Some(PlannedCell {
        excel_row: u32::try_from(row.checked_sub(1)?).ok()?,
        excel_col,
        excel_ref,
        value,
        unit,
        formula: cell.formula().map(str::to_string),
        translation: None,
        warning: cell.warning().map(str::to_string),
        format,
        compatibility: None,
        address,
    })
}

/// The Excel error code of a formula cell in error: the engine's error for
/// the formula, re-evaluated (the cell stores only the message).
fn error_code(workbook: &Workbook, sheet_index: usize, formula: Option<&str>) -> String {
    formula
        .and_then(|f| parse_formula(f).ok())
        .and_then(|expr| workbook.evaluate_expr(sheet_index, &expr).err())
        .map(|e| e.excel_code().to_string())
        .unwrap_or_else(|| "#VALUE!".to_string())
}

/// Errors that Excel raises in the same situations as Unicel: dividing by
/// zero and "not available" (`NA()`, failed lookups).
const EXCEL_CONSISTENT_ERRORS: [&str; 2] = ["#DIV/0!", "#N/A"];

/// Whether the plain-number outcome of an exported formula is Unicel's value.
pub(crate) fn fidelity(
    expected: &ExportValue,
    outcome: &Result<EvalResult, PlainError>,
) -> Result<(), String> {
    match (expected, outcome) {
        (ExportValue::Number(a), Ok(r)) => match r.value {
            EvalValue::Number(b) if numbers_agree(*a, b) => Ok(()),
            _ => Err(format!(
                "gives {} where Unicel shows {a}",
                r.to_display_text()
            )),
        },
        (ExportValue::Text(a), Ok(r)) => match &r.value {
            EvalValue::Text(b) if a == b => Ok(()),
            _ => Err(format!(
                "gives {:?} where Unicel shows {a:?}",
                r.to_display_text()
            )),
        },
        // A boolean equals the same boolean only, never the number 1 or 0.
        (ExportValue::Boolean(a), Ok(r)) => match &r.value {
            EvalValue::Boolean(b) if a == b => Ok(()),
            _ => Err(format!(
                "gives {} where Unicel shows {}",
                r.to_display_text(),
                boolean_text(*a)
            )),
        },
        // Excel coerces where Unicel fails (text in SUM, ranges in AND, text
        // compared with numbers), so an error is only trusted to recur in
        // Excel when it is one Excel raises the same way.
        (ExportValue::Error { code, .. }, Err(PlainError::Eval(e)))
            if e.excel_code() == code && EXCEL_CONSISTENT_ERRORS.contains(&code.as_str()) =>
        {
            Ok(())
        }
        (ExportValue::Error { code, .. }, Err(PlainError::Eval(_))) => Err(format!(
            "fails too, but Excel may compute a value where Unicel shows {code}"
        )),
        (ExportValue::Empty, _) => Err("cannot be compared: Unicel has no value".to_string()),
        (_, Err(e)) => Err(format!("fails: {e}")),
        (ExportValue::Error { code, .. }, Ok(r)) => Err(format!(
            "gives {} where Unicel shows {code}",
            r.to_display_text()
        )),
    }
}

/// Why Excel would not accept `name` as a defined name, if it would not.
fn excel_name_problem(name: &str) -> Option<String> {
    let valid_chars = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    let first_ok = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    if name.is_empty() || name.len() > 255 || !valid_chars || !first_ok {
        return Some("Excel does not accept it as a name".to_string());
    }
    let upper = name.to_ascii_uppercase();
    if upper == "TRUE" || upper == "FALSE" {
        return Some("it is an Excel keyword".to_string());
    }
    // A1 references (up to column XFD) and R1C1 references.
    let letters: String = upper
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect();
    let rest = &upper[letters.len()..];
    if !letters.is_empty()
        && letters.len() <= 3
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit())
    {
        return Some("Excel reads it as a cell reference".to_string());
    }
    let r1c1 = |s: &str| {
        let s = s.strip_prefix('R').unwrap_or(s);
        let s = s.trim_start_matches(|c: char| c.is_ascii_digit());
        let s = s.strip_prefix('C').unwrap_or(s);
        s.chars().all(|c| c.is_ascii_digit())
    };
    if (upper.starts_with('R') || upper.starts_with('C')) && r1c1(&upper) {
        return Some("Excel reads it as an R1C1 reference".to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::formula::EvalError;

    #[test]
    fn excel_rejects_names_that_look_like_references() {
        assert!(excel_name_problem("tax_rate").is_none());
        assert!(excel_name_problem("_private").is_none());
        assert!(excel_name_problem("value123").is_none());
        assert!(excel_name_problem("b1").is_some());
        assert!(excel_name_problem("abc12").is_some());
        assert!(excel_name_problem("r").is_some());
        assert!(excel_name_problem("c").is_some());
        assert!(excel_name_problem("r1c1").is_some());
        assert!(excel_name_problem("true").is_some());
        assert!(excel_name_problem("rate").is_none());
    }

    #[test]
    fn fidelity_compares_within_tolerance() {
        let n = |v: f64| Ok(EvalResult::scalar(v));
        assert!(fidelity(&ExportValue::Number(1.5), &n(1.5 + 1e-12)).is_ok());
        assert!(fidelity(&ExportValue::Number(1.5), &n(51.0)).is_err());
        assert!(fidelity(&ExportValue::Number(0.0), &n(1e-13)).is_ok());
        assert!(fidelity(
            &ExportValue::Text("a".into()),
            &Ok(EvalResult::text("a".into()))
        )
        .is_ok());
        assert!(fidelity(
            &ExportValue::Text("a".into()),
            &Ok(EvalResult::text("A".into()))
        )
        .is_err());
        assert!(fidelity(&ExportValue::Empty, &n(0.0)).is_err());
        let boolean = |b: bool| Ok(EvalResult::boolean(b));
        assert!(fidelity(&ExportValue::Boolean(true), &boolean(true)).is_ok());
        assert!(fidelity(&ExportValue::Boolean(true), &boolean(false)).is_err());
        assert!(fidelity(&ExportValue::Boolean(true), &n(1.0)).is_err());
        assert!(fidelity(&ExportValue::Number(1.0), &boolean(true)).is_err());
        let error = |code: &str| ExportValue::Error {
            code: code.to_string(),
            message: String::new(),
        };
        let div0 = || Err(PlainError::Eval(EvalError::DivisionByZero));
        assert!(fidelity(&error("#DIV/0!"), &div0()).is_ok());
        let invalid = Err(PlainError::Eval(EvalError::InvalidOperation("x".into())));
        assert!(fidelity(&error("#VALUE!"), &invalid).is_err());
        assert!(fidelity(
            &ExportValue::Number(1.0),
            &Err(PlainError::Parse("x".into()))
        )
        .is_err());
    }
}
