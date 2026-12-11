//! Typed arguments of each MCP tool.
//!
//! Each tool reads its arguments into one of these structs with
//! [`parse_args`], so a missing, mistyped or unknown field is a single
//! "Invalid params" tool error that names the field.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{Map, Value};

/// Tools that take no arguments.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

/// `get_sheet_structure`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetArgs {
    pub sheet_name: Option<String>,
}

/// `read_cell`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadCellArgs {
    pub cell_ref: String,
    pub sheet_name: Option<String>,
}

/// `read_range`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadRangeArgs {
    pub range: String,
    pub sheet_name: Option<String>,
}

/// `write_cell`. `value` is checked by the handler, since it takes several
/// JSON types.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteCellArgs {
    pub cell_ref: String,
    pub value: Value,
    pub unit: Option<String>,
    pub sheet_name: Option<String>,
}

/// `write_range`: one row of `values` per row of the range.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteRangeArgs {
    pub range: String,
    pub values: Vec<Vec<Value>>,
    pub sheet_name: Option<String>,
}

/// `save_workbook`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveWorkbookArgs {
    pub path: Option<String>,
}

/// `convert_value`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConvertValueArgs {
    pub value: f64,
    pub from_unit: String,
    pub to_unit: String,
}

/// `get_conversion_rate`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversionRateArgs {
    pub from_unit: String,
    pub to_unit: String,
}

/// `list_compatible_units` and `validate_unit`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitArgs {
    pub unit: String,
}

/// Read a tool's arguments into its struct.
///
/// Errors read `Invalid params: missing field `cell_ref``, `Invalid params:
/// unknown field `x`, expected ...` or `Invalid params: field `value`:
/// invalid type: ...`. serde does not say which field held a value of the
/// wrong type, so that field is found by removing each argument in turn: only
/// removing the culprit makes the type error go away.
pub fn parse_args<T: DeserializeOwned>(args: &Map<String, Value>) -> Result<T, String> {
    let attempt =
        |map: &Map<String, Value>| serde_json::from_value::<T>(Value::Object(map.clone()));
    let error = match attempt(args) {
        Ok(parsed) => return Ok(parsed),
        Err(error) => error.to_string(),
    };
    let is_type_error = error.starts_with("invalid type") || error.starts_with("invalid value");
    if is_type_error {
        for key in args.keys() {
            let mut without = args.clone();
            without.remove(key);
            let culprit = match attempt(&without) {
                Ok(_) => true,
                Err(other) => other.to_string().starts_with("missing field"),
            };
            if culprit {
                return Err(format!("Invalid params: field `{key}`: {error}"));
            }
        }
    }
    Err(format!("Invalid params: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            _ => panic!("not an object"),
        }
    }

    #[test]
    fn missing_field_is_named() {
        let error = parse_args::<ReadCellArgs>(&map(json!({}))).unwrap_err();
        assert_eq!(error, "Invalid params: missing field `cell_ref`");
    }

    #[test]
    fn mistyped_field_is_named() {
        let error = parse_args::<ConvertValueArgs>(&map(json!({"value": "ten", "from_unit": "m"})))
            .unwrap_err();
        assert!(
            error.starts_with("Invalid params: field `value`: invalid type"),
            "{error}"
        );

        let error = parse_args::<ReadCellArgs>(&map(json!({"cell_ref": 5}))).unwrap_err();
        assert!(
            error.starts_with("Invalid params: field `cell_ref`:"),
            "{error}"
        );
    }

    #[test]
    fn unknown_field_is_named() {
        let error =
            parse_args::<ReadCellArgs>(&map(json!({"cell_ref": "A1", "sheet": "S"}))).unwrap_err();
        assert!(error.contains("unknown field `sheet`"), "{error}");
    }

    #[test]
    fn optional_fields_may_be_left_out() {
        let args = parse_args::<ReadCellArgs>(&map(json!({"cell_ref": "A1"}))).unwrap();
        assert_eq!(args.cell_ref, "A1");
        assert!(args.sheet_name.is_none());
    }
}
