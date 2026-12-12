//! The JSON shapes the MCP server puts on the wire.
//!
//! Every tool and resource builds its cell, sheet, workbook and unit JSON
//! here, so one shape is used everywhere. `docs/MCP_SERVER.md` documents the
//! shapes.

use crate::core::{
    cell::{Cell, CellValue},
    display::{date_text, display_text},
    table::{CellAddr, Sheet},
    units::{BaseDimension, Dimension, UnitLibrary},
    workbook::{DisplayPreference, Workbook},
};
use serde_json::{json, Map, Value};

/// A cell as `read_cell` returns it:
/// `{cell_ref, value, unit: {canonical, dimension, display}, formula,
/// warnings, is_empty, is_number, is_text, is_error, is_boolean,
/// display_text}`, plus `format` (`date`, `datetime` or `time`) and `iso`
/// (the value as ISO text, `2024-01-31`) for a number shown as a date or
/// time.
///
/// `value` is a number (a date is its serial number), a string, a boolean
/// (`true`/`false`), `null` for an empty cell, or `{"error": message}`.
/// `display_text` is what the app's grid shows for the stored value.
pub fn cell_json(addr: &CellAddr, cell: &Cell) -> Value {
    let unit = cell.storage_unit().canonical();
    let mut json = json!({
        "cell_ref": addr.to_string(),
        "value": cell_value_json(cell.value()),
        "unit": {
            "canonical": cell.storage_unit().to_string(),
            "dimension": dimension_name(cell.storage_unit().dimension()),
            "display": cell.display_unit().to_string(),
        },
        "formula": cell.formula(),
        "warnings": cell.warning().map(|w| vec![w]).unwrap_or_default(),
        "is_empty": cell.is_empty(),
        "is_number": cell.is_number(),
        "is_text": cell.is_text(),
        "is_error": cell.is_error(),
        "is_boolean": cell.is_boolean(),
        "display_text": display_text(cell.value(), unit, cell.format(), library(), None),
    });
    let iso = cell
        .as_number()
        .and_then(|n| date_text(n, unit, cell.format(), library()));
    if let (Some(iso), Some(fields)) = (iso, json.as_object_mut()) {
        fields.insert("format".to_string(), json!(cell.format().name()));
        fields.insert("iso".to_string(), json!(iso));
    }
    json
}

/// The unit library used to show values.
fn library() -> &'static UnitLibrary {
    static LIBRARY: std::sync::OnceLock<UnitLibrary> = std::sync::OnceLock::new();
    LIBRARY.get_or_init(UnitLibrary::new)
}

fn cell_value_json(value: &CellValue) -> Value {
    match value {
        CellValue::Number(n) => json!(n),
        CellValue::Text(t) => json!(t),
        CellValue::Boolean(b) => json!(b),
        CellValue::Error(e) => json!({ "error": e }),
        CellValue::Empty => Value::Null,
    }
}

/// The stored cells of a sheet in row-major order (row 1 first, then by
/// column number, so `B1` comes before `AA1`).
pub fn sorted_cells(sheet: &Sheet) -> Vec<(CellAddr, &Cell)> {
    let mut addrs = sheet.cell_addresses();
    addrs.sort_by_key(row_major_key);
    addrs
        .into_iter()
        .filter_map(|addr| sheet.get(&addr).map(|cell| (addr, cell)))
        .collect()
}

/// Sort key that orders addresses row by row, then by column number.
pub fn row_major_key(addr: &CellAddr) -> (usize, usize, String) {
    (addr.row, addr.col.len(), addr.col.clone())
}

/// A sheet in the workbook listings: `{name, cell_count}`.
pub fn sheet_summary(sheet: &Sheet) -> Value {
    json!({
        "name": sheet.name(),
        "cell_count": sheet.cell_count(),
    })
}

/// Every sheet's summary, in workbook order.
fn sheet_summaries(workbook: &Workbook) -> Vec<Value> {
    (0..workbook.sheet_count())
        .filter_map(|i| workbook.get_sheet(i))
        .map(sheet_summary)
        .collect()
}

/// `list_tables`: `{tables: [sheet summary], active_sheet}`.
pub fn table_list(workbook: &Workbook) -> Value {
    json!({
        "tables": sheet_summaries(workbook),
        "active_sheet": workbook.active_sheet().name(),
    })
}

/// `get_workbook_metadata` and the `unicel://workbook` resource:
/// `{name, sheet_count, sheets: [sheet summary], active_sheet,
/// display_preference}`.
pub fn workbook_metadata(workbook: &Workbook) -> Value {
    let sheets = sheet_summaries(workbook);
    json!({
        "name": workbook.name(),
        "sheet_count": sheets.len(),
        "sheets": sheets,
        "active_sheet": workbook.active_sheet().name(),
        "display_preference": display_preference_name(workbook.settings().display_preference),
    })
}

/// `get_sheet_structure`: `{sheet_name, used_cells, cell_references}`, with
/// the references in row-major order.
pub fn sheet_structure(sheet: &Sheet) -> Value {
    let refs: Vec<String> = sorted_cells(sheet)
        .into_iter()
        .map(|(addr, _)| addr.to_string())
        .collect();
    json!({
        "sheet_name": sheet.name(),
        "used_cells": refs.len(),
        "cell_references": refs,
    })
}

/// The `unicel://sheet/{name}` resource: `{sheet_name, cell_count, cells}`,
/// each cell in the [`cell_json`] shape, in row-major order.
pub fn sheet_contents(sheet: &Sheet) -> Value {
    let cells: Vec<Value> = sorted_cells(sheet)
        .into_iter()
        .map(|(addr, cell)| cell_json(&addr, cell))
        .collect();
    json!({
        "sheet_name": sheet.name(),
        "cell_count": cells.len(),
        "cells": cells,
    })
}

/// The `unicel://units/domains` resource: every library symbol, sorted, and
/// the same symbols grouped by [`dimension_name`].
pub fn unit_catalog(library: &UnitLibrary) -> Value {
    let units: Vec<&str> = library.symbols().collect();
    let mut domains: Map<String, Value> = Map::new();
    for symbol in &units {
        if let Some(unit) = library.get(symbol) {
            let entry = domains
                .entry(dimension_name(unit.dimension()))
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(list) = entry {
                list.push(json!(symbol));
            }
        }
    }
    json!({
        "unit_count": units.len(),
        "units": units,
        "domains": domains,
    })
}

/// The wire name of a display preference: `AsEntered`, `Metric` or
/// `Imperial`.
pub fn display_preference_name(preference: DisplayPreference) -> &'static str {
    preference.name()
}

/// The stable wire form of a dimension.
///
/// Base dimensions are named `Length`, `Mass`, `Time`, `Currency`,
/// `Temperature` and `DigitalStorage`; a custom dimension is its own name
/// (`apples`, `%`, `Tok`). Positive powers are joined with `*`, each negative
/// power follows a `/`, and a power other than 1 is written `^n`:
/// `Length/Time`, `Length^2`, `Length*Mass/Time^2`, `1/Time`. Within each
/// side the order is always Length, Mass, Time, Currency, Temperature,
/// DigitalStorage, then custom names alphabetically (`USD/GB/month` is
/// `Currency/Time/DigitalStorage`). A dimension whose powers cancel is
/// `dimensionless`. The form depends only on the net exponents, so `m*s` and
/// `s*m` give the same text.
pub fn dimension_name(dimension: &Dimension) -> String {
    let exponents = dimension.exponents();
    if exponents.is_empty() {
        return "dimensionless".to_string();
    }
    let term = |base: &BaseDimension, power: i32| -> String {
        let name = base_dimension_name(base);
        if power == 1 {
            name.to_string()
        } else {
            format!("{name}^{power}")
        }
    };
    let numerator: Vec<String> = exponents
        .iter()
        .filter(|(_, power)| **power > 0)
        .map(|(base, power)| term(base, *power))
        .collect();
    let denominator: Vec<String> = exponents
        .iter()
        .filter(|(_, power)| **power < 0)
        .map(|(base, power)| term(base, -*power))
        .collect();

    let mut text = if numerator.is_empty() {
        "1".to_string()
    } else {
        numerator.join("*")
    };
    for part in denominator {
        text.push('/');
        text.push_str(&part);
    }
    text
}

fn base_dimension_name(base: &BaseDimension) -> &str {
    match base {
        BaseDimension::Length => "Length",
        BaseDimension::Mass => "Mass",
        BaseDimension::Time => "Time",
        BaseDimension::Currency => "Currency",
        BaseDimension::Temperature => "Temperature",
        BaseDimension::DigitalStorage => "DigitalStorage",
        BaseDimension::Custom(name) => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::units::{parse_unit, parse_unit_lenient};

    fn name_of(text: &str) -> String {
        let library = UnitLibrary::new();
        dimension_name(parse_unit(text, &library).unwrap().dimension())
    }

    #[test]
    fn dimension_names_are_stable_words() {
        assert_eq!(name_of(""), "dimensionless");
        assert_eq!(name_of("m"), "Length");
        assert_eq!(name_of("m/s"), "Length/Time");
        assert_eq!(name_of("ft^2"), "Length^2");
        assert_eq!(name_of("kg*m/s^2"), "Length*Mass/Time^2");
        assert_eq!(name_of("USD/GB/month"), "Currency/Time/DigitalStorage");
        assert_eq!(name_of("1/hr"), "1/Time");
        assert_eq!(name_of("m/m"), "dimensionless");
        assert_eq!(name_of("s*m"), name_of("m*s"));
    }

    #[test]
    fn custom_dimensions_use_their_name() {
        let library = UnitLibrary::new();
        let apples = parse_unit_lenient("apples", &library);
        assert_eq!(dimension_name(apples.dimension()), "apples");
        let per_day = parse_unit_lenient("apples/day", &library);
        assert_eq!(dimension_name(per_day.dimension()), "apples/Time");
    }

    #[test]
    fn row_major_order_puts_short_columns_first() {
        let mut addrs = [
            CellAddr::new("AA", 1),
            CellAddr::new("B", 2),
            CellAddr::new("B", 1),
            CellAddr::new("A", 10),
        ];
        addrs.sort_by_key(row_major_key);
        let text: Vec<String> = addrs.iter().map(|a| a.to_string()).collect();
        assert_eq!(text, ["B1", "AA1", "B2", "A10"]);
    }
}
