// MCP Tool Definitions and Handlers for Unicel

use super::args::*;
use super::document;
use super::serialize;
use super::types::*;
use crate::core::{
    address::{number_to_column, CellRange},
    cell::Cell,
    cell_input::parse_cell_entry,
    formula::arithmetic::formula_converter,
    table::CellAddr,
    units::{parse_unit, RateSource, Unit, UnitLibrary},
    workbook::Workbook,
};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

/// Said by every tool that changes the workbook.
const UNSAVED_NOTE: &str =
    "Changes are kept in memory only until save_workbook is called; they are lost if the server stops first.";

/// The value forms `write_cell` and `write_range` accept, for their schemas.
const VALUE_FORMS: &str = "A JSON number (with the optional unit), true or false (a boolean), \
    or text read exactly as if typed into a cell in Unicel: \"5 m\", \"$15\", \"15%\", \"USD 100\", \
    \"TRUE\", \"=A1*2\" (a formula), other text as text; null or \"\" clears the cell";

/// Registry of all available tools
pub fn get_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        // Read tools
        define_read_cell(),
        define_read_range(),
        define_get_sheet_structure(),
        define_list_tables(),
        // Write tools
        define_write_cell(),
        define_write_range(),
        define_save_workbook(),
        // Conversion tools
        define_convert_value(),
        define_get_conversion_rate(),
        define_list_compatible_units(),
        define_validate_unit(),
        // Schema tools
        define_get_workbook_metadata(),
    ]
}

// ============================================================================
// Tool Definitions
// ============================================================================

fn sheet_name_schema() -> Value {
    json!({
        "type": "string",
        "description": "Sheet name (optional, defaults to the active sheet)"
    })
}

fn define_read_cell() -> ToolDefinition {
    ToolDefinition {
        name: "read_cell".to_string(),
        description:
            "Read a single cell with full metadata including value, unit, formula, and warnings"
                .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "cell_ref": {
                    "type": "string",
                    "description": "Cell reference (e.g., 'A1', 'B5')"
                },
                "sheet_name": sheet_name_schema()
            },
            "required": ["cell_ref"],
            "additionalProperties": false
        }),
    }
}

fn define_read_range() -> ToolDefinition {
    ToolDefinition {
        name: "read_range".to_string(),
        description: "Read every stored cell of a rectangular range (e.g. 'A1:C10') in one call. \
            Cells come in row-major order, each in the read_cell shape; empty addresses are left out."
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "range": {
                    "type": "string",
                    "description": "Cell range (e.g., 'A1:B10'); a single cell reference is a 1x1 range"
                },
                "sheet_name": sheet_name_schema()
            },
            "required": ["range"],
            "additionalProperties": false
        }),
    }
}

fn define_get_sheet_structure() -> ToolDefinition {
    ToolDefinition {
        name: "get_sheet_structure".to_string(),
        description: "Get the structure of a sheet: its name and the references of its used cells"
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "sheet_name": sheet_name_schema()
            },
            "additionalProperties": false
        }),
    }
}

fn define_list_tables() -> ToolDefinition {
    ToolDefinition {
        name: "list_tables".to_string(),
        description: "List all available tables (sheets) in the workbook with their metadata"
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
    }
}

fn define_write_cell() -> ToolDefinition {
    ToolDefinition {
        name: "write_cell".to_string(),
        description: format!(
            "Write a value or formula to a single cell, then recalculate the workbook so the cell \
             and every formula that depends on it are up to date. Returns the cell as read_cell \
             would. {UNSAVED_NOTE}"
        ),
        input_schema: json!({
            "type": "object",
            "properties": {
                "cell_ref": {
                    "type": "string",
                    "description": "Cell reference (e.g., 'A1', 'B5')"
                },
                "value": {
                    "type": ["number", "string", "boolean", "null"],
                    "description": VALUE_FORMS
                },
                "unit": {
                    "type": "string",
                    "description": "Unit of a numeric value (e.g. 'USD', 'm', 'USD/hr'); must be a known unit. Only allowed with a number"
                },
                "sheet_name": sheet_name_schema()
            },
            "required": ["cell_ref", "value"],
            "additionalProperties": false
        }),
    }
}

fn define_write_range() -> ToolDefinition {
    ToolDefinition {
        name: "write_range".to_string(),
        description: format!(
            "Write a rectangular range of cells in one call, then recalculate once. `values` has \
             one array per row of the range, each with one value per column. Nothing is written \
             if any value is rejected. {UNSAVED_NOTE}"
        ),
        input_schema: json!({
            "type": "object",
            "properties": {
                "range": {
                    "type": "string",
                    "description": "Cell range (e.g., 'A1:C3')"
                },
                "values": {
                    "type": "array",
                    "description": format!(
                        "Rows of values, top to bottom. Each value: {VALUE_FORMS}; or an object {{\"value\": number, \"unit\": \"m\"}}"
                    ),
                    "items": {
                        "type": "array",
                        "items": {
                            "type": ["number", "string", "boolean", "null", "object"],
                            "properties": {
                                "value": { "type": ["number", "string", "boolean", "null"] },
                                "unit": { "type": "string" }
                            }
                        }
                    }
                },
                "sheet_name": sheet_name_schema()
            },
            "required": ["range", "values"],
            "additionalProperties": false
        }),
    }
}

fn define_save_workbook() -> ToolDefinition {
    ToolDefinition {
        name: "save_workbook".to_string(),
        description: "Save the workbook, with every change made through this server, as a \
            .usheet file. Without a path it saves to the file the server was started with (an \
            error if there is none); with a path it saves there and later saves default to it."
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "File to write (optional; defaults to the file the server was started with)"
                }
            },
            "additionalProperties": false
        }),
    }
}

fn define_convert_value() -> ToolDefinition {
    ToolDefinition {
        name: "convert_value".to_string(),
        description: "Convert a value from one unit to another, simple or compound \
            (e.g. 'm' to 'ft', 'USD/hr' to 'USD/month', '$' to 'EUR'), the way =CONVERT does in \
            the open workbook: currencies convert at the workbook's own currency rates (its unit \
            preferences, which its formulas and display use), and a currency it has no rate for \
            at the unit library's fixed rate"
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "value": {
                    "type": "number",
                    "description": "Value to convert"
                },
                "from_unit": {
                    "type": "string",
                    "description": "Source unit (e.g., 'USD', 'm', 'GB', 'USD/hr')"
                },
                "to_unit": {
                    "type": "string",
                    "description": "Target unit (e.g., 'EUR', 'ft', 'TB', 'USD/month')"
                }
            },
            "required": ["value", "from_unit", "to_unit"],
            "additionalProperties": false
        }),
    }
}

fn define_get_conversion_rate() -> ToolDefinition {
    ToolDefinition {
        name: "get_conversion_rate".to_string(),
        description: "Get the conversion rate between two units (simple or compound), as the \
            open workbook's formulas convert: currency rates are the workbook's own (a currency it \
            has no rate for uses the unit library's fixed rate). For an offset conversion such as \
            temperature there is no single rate: the result gives the formula instead."
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "from_unit": {
                    "type": "string",
                    "description": "Source unit"
                },
                "to_unit": {
                    "type": "string",
                    "description": "Target unit"
                }
            },
            "required": ["from_unit", "to_unit"],
            "additionalProperties": false
        }),
    }
}

fn define_list_compatible_units() -> ToolDefinition {
    ToolDefinition {
        name: "list_compatible_units".to_string(),
        description: "List the unit library's symbols that have the same dimension as a given unit"
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "unit": {
                    "type": "string",
                    "description": "Unit to check compatibility for"
                }
            },
            "required": ["unit"],
            "additionalProperties": false
        }),
    }
}

fn define_validate_unit() -> ToolDefinition {
    ToolDefinition {
        name: "validate_unit".to_string(),
        description: "Validate if a unit is recognized and get its canonical form".to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {
                "unit": {
                    "type": "string",
                    "description": "Unit string to validate"
                }
            },
            "required": ["unit"],
            "additionalProperties": false
        }),
    }
}

fn define_get_workbook_metadata() -> ToolDefinition {
    ToolDefinition {
        name: "get_workbook_metadata".to_string(),
        description: "Get metadata about the entire workbook: its name, sheets, active sheet and \
            display preference"
            .to_string(),
        input_schema: json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false
        }),
    }
}

// ============================================================================
// Tool Handlers
// ============================================================================

pub struct ToolHandler {
    workbook: Arc<Mutex<Workbook>>,
    unit_library: Arc<UnitLibrary>,
    /// Where `save_workbook` writes when it is given no path.
    file_path: Mutex<Option<PathBuf>>,
}

impl ToolHandler {
    pub fn new(workbook: Arc<Mutex<Workbook>>, unit_library: Arc<UnitLibrary>) -> Self {
        Self {
            workbook,
            unit_library,
            file_path: Mutex::new(None),
        }
    }

    /// Set the file `save_workbook` writes to when it is given no path.
    pub fn with_file_path(self, path: Option<PathBuf>) -> Self {
        Self {
            file_path: Mutex::new(path),
            ..self
        }
    }

    pub fn handle_tool_call(
        &self,
        name: &str,
        arguments: Option<HashMap<String, Value>>,
    ) -> CallToolResult {
        let args: Map<String, Value> = arguments.unwrap_or_default().into_iter().collect();

        let result = match name {
            "read_cell" => self.handle_read_cell(&args),
            "read_range" => self.handle_read_range(&args),
            "get_sheet_structure" => self.handle_get_sheet_structure(&args),
            "list_tables" => self.handle_list_tables(&args),
            "write_cell" => self.handle_write_cell(&args),
            "write_range" => self.handle_write_range(&args),
            "save_workbook" => self.handle_save_workbook(&args),
            "convert_value" => self.handle_convert_value(&args),
            "get_conversion_rate" => self.handle_get_conversion_rate(&args),
            "list_compatible_units" => self.handle_list_compatible_units(&args),
            "validate_unit" => self.handle_validate_unit(&args),
            "get_workbook_metadata" => self.handle_get_workbook_metadata(&args),
            _ => Err(format!("Unknown tool: {}", name)),
        }
        .and_then(|value| {
            serde_json::to_string_pretty(&value)
                .map_err(|e| format!("Cannot serialise the result: {e}"))
        });

        match result {
            Ok(content) => CallToolResult {
                content: vec![ToolContent::Text { text: content }],
                is_error: Some(false),
            },
            Err(error) => CallToolResult {
                content: vec![ToolContent::Text { text: error }],
                is_error: Some(true),
            },
        }
    }

    fn lock_workbook(&self) -> Result<MutexGuard<'_, Workbook>, String> {
        self.workbook.lock().map_err(|_| {
            "The workbook is unavailable: an earlier operation failed while holding it".to_string()
        })
    }

    fn handle_read_cell(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: ReadCellArgs = parse_args(args)?;
        let addr = parse_cell_ref(&args.cell_ref)?;

        let workbook = self.lock_workbook()?;
        let index = sheet_index(&workbook, args.sheet_name.as_deref())?;
        let sheet = workbook
            .get_sheet(index)
            .ok_or_else(|| format!("No sheet at index {index}"))?;

        let cell = sheet
            .get(&addr)
            .ok_or_else(|| format!("Cell {} is empty or does not exist", args.cell_ref))?;

        Ok(serialize::cell_json(&addr, cell))
    }

    fn handle_read_range(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: ReadRangeArgs = parse_args(args)?;
        let (start, end, range) = parse_range(&args.range)?;

        let workbook = self.lock_workbook()?;
        let index = sheet_index(&workbook, args.sheet_name.as_deref())?;
        let sheet = workbook
            .get_sheet(index)
            .ok_or_else(|| format!("No sheet at index {index}"))?;

        // Walk the stored cells rather than the rectangle, so a huge range
        // costs no more than the sheet's contents.
        let cells: Vec<Value> = serialize::sorted_cells(sheet)
            .into_iter()
            .filter(|(addr, _)| range.contains(addr))
            .map(|(addr, cell)| serialize::cell_json(&addr, cell))
            .collect();

        Ok(json!({
            "range": format!("{start}:{end}"),
            "sheet_name": sheet.name(),
            "row_count": range.height(),
            "col_count": range.width(),
            "cell_count": cells.len(),
            "cells": cells,
        }))
    }

    fn handle_get_sheet_structure(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: SheetArgs = parse_args(args)?;
        let workbook = self.lock_workbook()?;
        let index = sheet_index(&workbook, args.sheet_name.as_deref())?;
        let sheet = workbook
            .get_sheet(index)
            .ok_or_else(|| format!("No sheet at index {index}"))?;
        Ok(serialize::sheet_structure(sheet))
    }

    fn handle_list_tables(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let NoArgs {} = parse_args(args)?;
        let workbook = self.lock_workbook()?;
        Ok(serialize::table_list(&workbook))
    }

    fn handle_write_cell(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: WriteCellArgs = parse_args(args)?;
        let addr = parse_cell_ref(&args.cell_ref)?;
        let cell = cell_from_input(&args.value, args.unit.as_deref(), &self.unit_library)?;

        let mut workbook = self.lock_workbook()?;
        let index = sheet_index(&workbook, args.sheet_name.as_deref())?;
        write_cells(&mut workbook, index, vec![(addr.clone(), cell)])?;

        let sheet = workbook
            .get_sheet(index)
            .ok_or_else(|| format!("No sheet at index {index}"))?;
        let written = sheet
            .get(&addr)
            .map(|cell| serialize::cell_json(&addr, cell))
            .unwrap_or(Value::Null);

        Ok(json!({
            "success": true,
            "cell_ref": addr.to_string(),
            "sheet_name": sheet.name(),
            "cell": written,
            "saved": false,
        }))
    }

    fn handle_write_range(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: WriteRangeArgs = parse_args(args)?;
        let (start, end, range) = parse_range(&args.range)?;

        if args.values.len() != range.height() {
            return Err(format!(
                "Range {start}:{end} has {} rows but `values` has {}",
                range.height(),
                args.values.len()
            ));
        }
        if let Some((row, values)) = args
            .values
            .iter()
            .enumerate()
            .find(|(_, values)| values.len() != range.width())
        {
            return Err(format!(
                "Range {start}:{end} has {} columns but row {} of `values` has {}",
                range.width(),
                row + 1,
                values.len()
            ));
        }

        let mut cells = Vec::with_capacity(range.len());
        for (addr, value) in range.addresses().zip(args.values.iter().flatten()) {
            let cell = range_value_to_cell(value, &self.unit_library)
                .map_err(|e| format!("{addr}: {e}"))?;
            cells.push((addr, cell));
        }
        let count = cells.len();

        let mut workbook = self.lock_workbook()?;
        let index = sheet_index(&workbook, args.sheet_name.as_deref())?;
        write_cells(&mut workbook, index, cells)?;
        let sheet_name = workbook
            .get_sheet(index)
            .map(|sheet| sheet.name().to_string())
            .unwrap_or_default();

        Ok(json!({
            "success": true,
            "range": format!("{start}:{end}"),
            "sheet_name": sheet_name,
            "cells_written": count,
            "saved": false,
        }))
    }

    fn handle_save_workbook(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: SaveWorkbookArgs = parse_args(args)?;
        let mut file_path = self
            .file_path
            .lock()
            .map_err(|_| "The file path is unavailable: an earlier save failed".to_string())?;
        let path = match args.path {
            Some(path) if !path.trim().is_empty() => PathBuf::from(path),
            _ => file_path.clone().ok_or(
                "No path given and the server was not started with a workbook file: pass `path`",
            )?,
        };

        let workbook = self.lock_workbook()?;
        document::save_workbook(&workbook, &path)?;
        *file_path = Some(path.clone());

        Ok(json!({
            "success": true,
            "path": path.display().to_string(),
        }))
    }

    fn handle_convert_value(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: ConvertValueArgs = parse_args(args)?;
        let rule = {
            let workbook = self.lock_workbook()?;
            conversion_rule(
                &args.from_unit,
                &args.to_unit,
                &self.unit_library,
                workbook.unit_preferences(),
            )?
        };
        let converted = rule.apply(args.value);

        let mut result = json!({
            "original": {
                "value": args.value,
                "unit": args.from_unit,
            },
            "converted": {
                "value": converted,
                "unit": args.to_unit,
            },
        });
        if rule.offset == 0.0 {
            result["conversion_rate"] = json!(rule.scale);
        } else {
            result["conversion_formula"] = json!(rule.describe(&args.from_unit, &args.to_unit));
        }
        Ok(result)
    }

    fn handle_get_conversion_rate(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: ConversionRateArgs = parse_args(args)?;
        let rule = {
            let workbook = self.lock_workbook()?;
            conversion_rule(
                &args.from_unit,
                &args.to_unit,
                &self.unit_library,
                workbook.unit_preferences(),
            )?
        };

        let mut result = json!({
            "from_unit": args.from_unit,
            "to_unit": args.to_unit,
            "linear": rule.offset == 0.0,
            "formula": rule.describe(&args.from_unit, &args.to_unit),
        });
        if rule.offset == 0.0 {
            result["rate"] = json!(rule.scale);
        }
        Ok(result)
    }

    fn handle_list_compatible_units(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: UnitArgs = parse_args(args)?;
        let unit = parse_unit(&args.unit, &self.unit_library)
            .map_err(|e| format!("Invalid unit '{}': {}", args.unit, e))?;

        let compatible: Vec<&str> = self
            .unit_library
            .symbols()
            .filter(|symbol| {
                self.unit_library
                    .get(symbol)
                    .is_some_and(|other| other.is_compatible(&unit))
            })
            .collect();

        Ok(json!({
            "unit": args.unit,
            "dimension": serialize::dimension_name(unit.dimension()),
            "compatible_units": compatible,
            "count": compatible.len(),
        }))
    }

    fn handle_validate_unit(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let args: UnitArgs = parse_args(args)?;
        Ok(match parse_unit(&args.unit, &self.unit_library) {
            Ok(unit) => json!({
                "valid": true,
                "input": args.unit,
                "canonical": unit.to_string(),
                "dimension": serialize::dimension_name(unit.dimension()),
            }),
            Err(e) => json!({
                "valid": false,
                "input": args.unit,
                "error": e.to_string(),
            }),
        })
    }

    fn handle_get_workbook_metadata(&self, args: &Map<String, Value>) -> Result<Value, String> {
        let NoArgs {} = parse_args(args)?;
        let workbook = self.lock_workbook()?;
        Ok(serialize::workbook_metadata(&workbook))
    }
}

// ============================================================================
// Helpers
// ============================================================================

/// The index of the named sheet, or of the active sheet when no name is
/// given. An unknown name is an error listing the sheets there are.
pub fn sheet_index(workbook: &Workbook, name: Option<&str>) -> Result<usize, String> {
    let Some(name) = name else {
        return Ok(workbook.active_sheet_index());
    };
    let names: Vec<&str> = (0..workbook.sheet_count())
        .filter_map(|i| workbook.get_sheet(i))
        .map(|sheet| sheet.name())
        .collect();
    names.iter().position(|n| *n == name).ok_or_else(|| {
        format!(
            "Unknown sheet '{name}'. Available sheets: {}",
            names
                .iter()
                .map(|n| format!("'{n}'"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// Parse an A1 reference strictly: letters, then a row number from 1.
fn parse_cell_ref(text: &str) -> Result<CellAddr, String> {
    let text = text.trim();
    let letters = text.chars().take_while(char::is_ascii_alphabetic).count();
    let digits = &text[letters..];
    let valid = letters > 0
        && !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && !digits.starts_with('0');
    if !valid {
        return Err(format!(
            "Invalid cell reference: '{text}' (expected a column and a row, like 'A1')"
        ));
    }
    CellAddr::from_string(text).map_err(|e| format!("Invalid cell reference: {e}"))
}

/// Parse `A1:B3` (or a single `A1`) into its normalised corners and range.
fn parse_range(text: &str) -> Result<(CellAddr, CellAddr, CellRange), String> {
    let (first, second) = text.split_once(':').unwrap_or((text, text));
    let a = parse_cell_ref(first).map_err(|e| format!("Invalid range '{text}': {e}"))?;
    let b = parse_cell_ref(second).map_err(|e| format!("Invalid range '{text}': {e}"))?;
    let range = CellRange::new(&a, &b).map_err(|e| format!("Invalid range '{text}': {e}"))?;
    // Normalise the corners to top-left and bottom-right.
    let (col_a, col_b) = (
        a.col_number().map_err(|e| e.to_string())?,
        b.col_number().map_err(|e| e.to_string())?,
    );
    let column = |n: usize| number_to_column(n).map_err(|e| e.to_string());
    let start = CellAddr::new(column(col_a.min(col_b))?, a.row.min(b.row));
    let end = CellAddr::new(column(col_a.max(col_b))?, a.row.max(b.row));
    Ok((start, end, range))
}

/// The cell a `write_cell` value (and its optional unit) describes.
///
/// A number takes the unit, read with the strict unit parser. Text is read
/// exactly as the app reads typed input ([`parse_cell_entry`]). `true` and
/// `false` are a boolean cell. `null` is an empty cell.
fn cell_from_input(
    value: &Value,
    unit: Option<&str>,
    library: &UnitLibrary,
) -> Result<Cell, String> {
    match value {
        Value::Number(number) => {
            let number = number
                .as_f64()
                .ok_or_else(|| format!("Invalid number: {number}"))?;
            let unit = match unit {
                Some(text) => parse_unit(text, library)
                    .map_err(|e| format!("Invalid unit '{}': {}", text, e))?,
                None => Unit::dimensionless(),
            };
            Ok(Cell::new(number, unit))
        }
        Value::String(text) => {
            if unit.is_some() {
                return Err(
                    "`unit` goes with a number value; for text, write the unit in the \
                    text (\"5 m\") or send the number as a JSON number"
                        .to_string(),
                );
            }
            Ok(parse_cell_entry(text, library).into_cell())
        }
        Value::Null => {
            if unit.is_some() {
                return Err("`unit` goes with a number value, not null".to_string());
            }
            Ok(Cell::empty())
        }
        Value::Bool(value) => {
            if unit.is_some() {
                return Err("`unit` goes with a number value; a boolean has no unit".to_string());
            }
            Ok(Cell::with_boolean(*value))
        }
        other => Err(format!(
            "Invalid value {other}: expected a number, text, a boolean or null"
        )),
    }
}

/// The cell a `write_range` element describes: any `write_cell` value, or an
/// object `{"value": ..., "unit": "..."}`.
fn range_value_to_cell(value: &Value, library: &UnitLibrary) -> Result<Cell, String> {
    match value {
        Value::Object(fields) => {
            if let Some(key) = fields.keys().find(|k| *k != "value" && *k != "unit") {
                return Err(format!(
                    "unknown field `{key}` (a value object has `value` and `unit`)"
                ));
            }
            let inner = fields
                .get("value")
                .ok_or("missing field `value` in a value object")?;
            let unit = match fields.get("unit") {
                None | Some(Value::Null) => None,
                Some(Value::String(unit)) => Some(unit.as_str()),
                Some(other) => return Err(format!("`unit` must be text, not {other}")),
            };
            cell_from_input(inner, unit, library)
        }
        other => cell_from_input(other, None, library),
    }
}

/// Set cells on one sheet, then recalculate. If any cell is refused (a
/// formula that does not parse, a circular reference, on one sheet or
/// across sheets) the cells already set are put back as they were and
/// nothing changes.
fn write_cells(
    workbook: &mut Workbook,
    index: usize,
    cells: Vec<(CellAddr, Cell)>,
) -> Result<(), String> {
    if index >= workbook.sheet_count() {
        return Err(format!("No sheet at index {index}"));
    }
    // The workbook registers what each formula reads on every sheet, so a
    // cycle through another sheet is refused like one on this sheet.
    let mut previous: Vec<(CellAddr, Option<Cell>)> = Vec::with_capacity(cells.len());
    for (addr, cell) in cells {
        let old = workbook
            .get_sheet(index)
            .and_then(|sheet| sheet.get(&addr))
            .cloned();
        if let Err(error) = workbook.set_cell(index, addr.clone(), cell) {
            if let Some(sheet) = workbook.get_sheet_mut(index) {
                for (addr, old) in previous.into_iter().rev() {
                    match old {
                        Some(old) => sheet.set_deferred(addr, old),
                        None => {
                            sheet.remove(&addr);
                        }
                    }
                }
            }
            workbook.rebuild_dependencies();
            document::recalculate_all(workbook)?;
            return Err(format!("Cannot write {addr}: {error}"));
        }
        previous.push((addr, old));
    }
    document::recalculate_after_write(workbook, index)
}

/// How one unit converts to another: `to = from * scale + offset`.
struct ConversionRule {
    scale: f64,
    offset: f64,
}

impl ConversionRule {
    fn apply(&self, value: f64) -> f64 {
        value * self.scale + self.offset
    }

    /// `1 USD = 0.92 EUR` for a linear rule, `F = C × 1.8 + 32` for one
    /// with an offset.
    fn describe(&self, from: &str, to: &str) -> String {
        if self.offset == 0.0 {
            format!("1 {from} = {} {to}", self.scale)
        } else {
            let sign = if self.offset < 0.0 { '-' } else { '+' };
            format!(
                "{to} = {from} × {} {sign} {}",
                tidy(self.scale),
                tidy(self.offset.abs())
            )
        }
    }
}

/// A number with float noise rounded off (`1.8000000000000003` → `1.8`).
fn tidy(value: f64) -> String {
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

/// Work out how `from` converts to `to`, the way `=CONVERT` does in the
/// workbook whose currency rates are `rates`: both are read with the strict
/// unit parser and must have the same dimension, and the value converts
/// through the unit conversion service as formulas convert
/// ([`formula_converter`]).
fn conversion_rule(
    from: &str,
    to: &str,
    library: &UnitLibrary,
    rates: &dyn RateSource,
) -> Result<ConversionRule, String> {
    let from_unit =
        parse_unit(from, library).map_err(|e| format!("Invalid unit '{}': {}", from, e))?;
    let to_unit = parse_unit(to, library).map_err(|e| format!("Invalid unit '{}': {}", to, e))?;
    let cannot = || format!("Cannot convert from {from} to {to}");
    if !from_unit.is_compatible(&to_unit) {
        return Err(format!(
            "{}: {} is {} but {} is {}",
            cannot(),
            from,
            serialize::dimension_name(from_unit.dimension()),
            to,
            serialize::dimension_name(to_unit.dimension())
        ));
    }
    if from_unit.is_equal(&to_unit) {
        return Ok(ConversionRule {
            scale: 1.0,
            offset: 0.0,
        });
    }
    let converter = formula_converter(library, rates);
    let convert = |value: f64| {
        converter
            .convert_unit(value, &from_unit, &to_unit)
            .ok()
            .filter(|v| v.is_finite())
    };
    let offset = convert(0.0).ok_or_else(cannot)?;
    let one = convert(1.0).ok_or_else(cannot)?;
    // Snap float noise in a zero offset to exactly zero.
    let offset = if offset.abs() < 1e-12 { 0.0 } else { offset };
    Ok(ConversionRule {
        scale: one - offset,
        offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_cell_refs() {
        assert!(parse_cell_ref("A1").is_ok());
        assert!(parse_cell_ref("aa10").is_ok());
        for bad in ["", "A", "1", "A0", "A1B", "Sheet2!A1", "A 1"] {
            assert!(parse_cell_ref(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn ranges_are_normalised() {
        let (start, end, range) = parse_range("B3:A1").unwrap();
        assert_eq!(start.to_string(), "A1");
        assert_eq!(end.to_string(), "B3");
        assert_eq!((range.height(), range.width()), (3, 2));
        let (start, end, _) = parse_range("C2").unwrap();
        assert_eq!(
            (start.to_string(), end.to_string()),
            ("C2".into(), "C2".into())
        );
    }

    use crate::core::units::LibraryRates;

    #[test]
    fn offset_rule_is_described_as_a_formula() {
        let library = UnitLibrary::new();
        let rule = conversion_rule("C", "F", &library, &LibraryRates).unwrap();
        assert!((rule.scale - 1.8).abs() < 1e-9);
        assert!((rule.offset - 32.0).abs() < 1e-9);
        assert_eq!(rule.describe("C", "F"), "F = C × 1.8 + 32");
    }
}
