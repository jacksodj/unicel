// MCP Server Integration Tests

use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use unicel_lib::core::{
    cell::Cell,
    table::CellAddr,
    units::{BaseDimension, Unit, UnitLibrary},
    workbook::Workbook,
};
use unicel_lib::mcp::{get_tool_definitions, McpServer, ToolHandler};

#[test]
fn test_tool_definitions() {
    let tools = get_tool_definitions();

    // Exactly the implemented tools are advertised: no stubs.
    let tool_names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
    assert_eq!(
        tool_names,
        [
            "read_cell",
            "read_range",
            "get_sheet_structure",
            "list_tables",
            "write_cell",
            "write_range",
            "save_workbook",
            "convert_value",
            "get_conversion_rate",
            "list_compatible_units",
            "validate_unit",
            "get_workbook_metadata",
        ]
    );

    // Verify each tool has required fields
    for tool in &tools {
        assert!(!tool.name.is_empty(), "Tool name should not be empty");
        assert!(
            !tool.description.is_empty(),
            "Tool description should not be empty"
        );
        // input_schema should be a valid JSON object
        assert!(
            tool.input_schema.is_object(),
            "Tool input_schema should be an object"
        );
    }
}

#[test]
fn test_read_cell_tool() {
    let mut workbook = Workbook::new("Test");
    let sheet = workbook.active_sheet_mut();

    // Set up test data
    let addr = CellAddr::new("A", 1);
    let cell = Cell::new(100.0, Unit::simple("USD", BaseDimension::Currency));
    sheet.set(addr, cell).unwrap();

    // Create tool handler
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // Call read_cell tool
    let mut args = HashMap::new();
    args.insert("cell_ref".to_string(), json!("A1"));

    let result = handler.handle_tool_call("read_cell", Some(args));

    assert_eq!(result.is_error, Some(false), "Should not be an error");
    assert_eq!(result.content.len(), 1, "Should have one content item");

    // Parse the JSON response
    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["cell_ref"], "A1");
        assert_eq!(response["value"], 100.0);
        assert_eq!(response["unit"]["canonical"], "USD");
        assert_eq!(response["is_number"], true);
        assert_eq!(response["is_empty"], false);
    } else {
        panic!("Expected text content");
    }
}

#[test]
fn test_write_cell_tool() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(Arc::clone(&workbook), unit_library);

    // Write a number with unit
    let mut args = HashMap::new();
    args.insert("cell_ref".to_string(), json!("B2"));
    args.insert("value".to_string(), json!(42.5));
    args.insert("unit".to_string(), json!("m"));

    let result = handler.handle_tool_call("write_cell", Some(args));

    assert_eq!(result.is_error, Some(false), "Should not be an error");

    // Verify the cell was written
    let workbook = workbook.lock().unwrap();
    let sheet = workbook.active_sheet();
    let addr = CellAddr::new("B", 2);
    let cell = sheet.get(&addr).unwrap();

    assert_eq!(cell.as_number(), Some(42.5));
    assert_eq!(cell.storage_unit().canonical(), "m");
}

#[test]
fn test_write_text_cell() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(Arc::clone(&workbook), unit_library);

    // Write text
    let mut args = HashMap::new();
    args.insert("cell_ref".to_string(), json!("C3"));
    args.insert("value".to_string(), json!("Hello, World!"));

    let result = handler.handle_tool_call("write_cell", Some(args));

    assert_eq!(result.is_error, Some(false));

    // Verify the text was written
    let workbook = workbook.lock().unwrap();
    let sheet = workbook.active_sheet();
    let addr = CellAddr::new("C", 3);
    let cell = sheet.get(&addr).unwrap();

    assert_eq!(cell.as_text(), Some("Hello, World!"));
    assert!(cell.is_text());
}

#[test]
fn test_write_formula_cell() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(Arc::clone(&workbook), unit_library);

    // Write formula
    let mut args = HashMap::new();
    args.insert("cell_ref".to_string(), json!("D4"));
    args.insert("value".to_string(), json!("=A1 + B2"));

    let result = handler.handle_tool_call("write_cell", Some(args));

    assert_eq!(result.is_error, Some(false));

    // Verify the formula was written
    let workbook = workbook.lock().unwrap();
    let sheet = workbook.active_sheet();
    let addr = CellAddr::new("D", 4);
    let cell = sheet.get(&addr).unwrap();

    assert_eq!(cell.formula(), Some("=A1 + B2"));
}

#[test]
fn test_convert_value_tool() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // Convert meters to feet
    let mut args = HashMap::new();
    args.insert("value".to_string(), json!(10.0));
    args.insert("from_unit".to_string(), json!("m"));
    args.insert("to_unit".to_string(), json!("ft"));

    let result = handler.handle_tool_call("convert_value", Some(args));

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["original"]["value"], 10.0);
        assert_eq!(response["original"]["unit"], "m");
        assert_eq!(response["converted"]["unit"], "ft");

        // 10 meters ≈ 32.8084 feet
        let converted = response["converted"]["value"].as_f64().unwrap();
        assert!(
            (converted - 32.8084).abs() < 0.001,
            "Conversion should be approximately 32.8084 feet"
        );
    }
}

#[test]
fn test_get_conversion_rate() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // Get USD to EUR rate
    let mut args = HashMap::new();
    args.insert("from_unit".to_string(), json!("USD"));
    args.insert("to_unit".to_string(), json!("EUR"));

    let result = handler.handle_tool_call("get_conversion_rate", Some(args));

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["from_unit"], "USD");
        assert_eq!(response["to_unit"], "EUR");
        assert!(response["rate"].is_number());
        assert!(response["formula"].is_string());
    }
}

#[test]
fn test_list_compatible_units() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // List units compatible with meters
    let mut args = HashMap::new();
    args.insert("unit".to_string(), json!("m"));

    let result = handler.handle_tool_call("list_compatible_units", Some(args));

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["unit"], "m");
        assert!(response["compatible_units"].is_array());

        let compatible = response["compatible_units"].as_array().unwrap();
        // Should include m, cm, mm, km, in, ft, yd, mi
        assert!(
            compatible.len() >= 8,
            "Should have at least 8 compatible length units"
        );

        // Verify some expected units are present
        let unit_strings: Vec<String> = compatible
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();

        assert!(unit_strings.contains(&"m".to_string()));
        assert!(unit_strings.contains(&"cm".to_string()));
        assert!(unit_strings.contains(&"ft".to_string()));
        assert!(unit_strings.contains(&"km".to_string()));
    }
}

#[test]
fn test_validate_unit() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // Validate a valid unit
    let mut args = HashMap::new();
    args.insert("unit".to_string(), json!("USD"));

    let result = handler.handle_tool_call("validate_unit", Some(args));

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["valid"], true);
        assert_eq!(response["input"], "USD");
        assert_eq!(response["canonical"], "USD");
    }

    // Validate an invalid unit
    let mut args = HashMap::new();
    args.insert("unit".to_string(), json!("INVALID_UNIT"));

    let result = handler.handle_tool_call("validate_unit", Some(args));

    assert_eq!(result.is_error, Some(false)); // Tool succeeds but unit is invalid

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["valid"], false);
        assert_eq!(response["input"], "INVALID_UNIT");
        assert!(response["error"].is_string());
    }
}

#[test]
fn test_list_tables() {
    let mut workbook = Workbook::new("Test Workbook");
    workbook.add_sheet_with_name("Sales Data").unwrap();
    workbook.add_sheet_with_name("Analytics").unwrap();

    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    let result = handler.handle_tool_call("list_tables", None);

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert!(response["tables"].is_array());
        let tables = response["tables"].as_array().unwrap();
        assert_eq!(tables.len(), 3); // Sheet1, Sales Data, Analytics

        // Verify sheet names
        let sheet_names: Vec<String> = tables
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();

        assert!(sheet_names.contains(&"Sheet1".to_string()));
        assert!(sheet_names.contains(&"Sales Data".to_string()));
        assert!(sheet_names.contains(&"Analytics".to_string()));
    }
}

#[test]
fn test_get_workbook_metadata() {
    let mut workbook = Workbook::new("My Test Workbook");
    workbook.add_sheet_with_name("Data").unwrap();

    // Add some cells
    {
        let sheet = workbook.active_sheet_mut();
        sheet
            .set(
                CellAddr::new("A", 1),
                Cell::new(10.0, Unit::dimensionless()),
            )
            .unwrap();
        sheet
            .set(
                CellAddr::new("A", 2),
                Cell::new(20.0, Unit::dimensionless()),
            )
            .unwrap();
    }

    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    let result = handler.handle_tool_call("get_workbook_metadata", None);

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert_eq!(response["name"], "My Test Workbook");
        assert_eq!(response["sheet_count"], 2);
        assert!(response["sheets"].is_array());
        assert!(response["active_sheet"].is_string());
        assert!(response["display_preference"].is_string());
    }
}

#[test]
fn test_get_sheet_structure() {
    let mut workbook = Workbook::new("Test");

    // Add several cells
    {
        let sheet = workbook.active_sheet_mut();
        sheet
            .set(CellAddr::new("A", 1), Cell::new(1.0, Unit::dimensionless()))
            .unwrap();
        sheet
            .set(CellAddr::new("A", 2), Cell::new(2.0, Unit::dimensionless()))
            .unwrap();
        sheet
            .set(CellAddr::new("B", 1), Cell::new(3.0, Unit::dimensionless()))
            .unwrap();
        sheet
            .set(CellAddr::new("C", 5), Cell::new(4.0, Unit::dimensionless()))
            .unwrap();
    }

    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    let result = handler.handle_tool_call("get_sheet_structure", None);

    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();

        assert!(response["sheet_name"].is_string());
        assert_eq!(response["used_cells"], 4);
        assert!(response["cell_references"].is_array());

        let cell_refs = response["cell_references"].as_array().unwrap();
        assert_eq!(cell_refs.len(), 4);
    }
}

#[test]
fn test_unknown_tool() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    let result = handler.handle_tool_call("non_existent_tool", None);

    assert_eq!(
        result.is_error,
        Some(true),
        "Should be an error for unknown tool"
    );

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        assert!(text.contains("Unknown tool"));
    }
}

#[test]
fn test_invalid_cell_reference() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // Try to read with invalid cell reference
    let mut args = HashMap::new();
    args.insert("cell_ref".to_string(), json!("INVALID"));

    let result = handler.handle_tool_call("read_cell", Some(args));

    assert_eq!(
        result.is_error,
        Some(true),
        "Should be an error for invalid cell reference"
    );
}

#[test]
fn test_read_empty_cell() {
    let workbook = Workbook::new("Test");
    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // Try to read an empty cell
    let mut args = HashMap::new();
    args.insert("cell_ref".to_string(), json!("Z99"));

    let result = handler.handle_tool_call("read_cell", Some(args));

    // Reading an empty cell should return an error since it doesn't exist
    assert_eq!(
        result.is_error,
        Some(true),
        "Should be an error for empty/non-existent cell"
    );
}

#[test]
fn test_server_creation() {
    let workbook = Workbook::new("Test");
    let unit_library = UnitLibrary::new();
    let _server = McpServer::new(workbook, unit_library);

    // Just verify we can create a server without panicking
}

#[test]
fn test_multi_sheet_operations() {
    let mut workbook = Workbook::new("Multi-Sheet Test");
    workbook.add_sheet_with_name("Sheet2").unwrap();
    workbook.add_sheet_with_name("Sheet3").unwrap();

    // Add cells to different sheets
    {
        let sheet1 = workbook.get_sheet_mut(0).unwrap();
        sheet1
            .set(
                CellAddr::new("A", 1),
                Cell::new(100.0, Unit::simple("USD", BaseDimension::Currency)),
            )
            .unwrap();
    }
    {
        let sheet2 = workbook.get_sheet_mut(1).unwrap();
        sheet2
            .set(
                CellAddr::new("B", 2),
                Cell::new(200.0, Unit::simple("EUR", BaseDimension::Currency)),
            )
            .unwrap();
    }

    let workbook = Arc::new(Mutex::new(workbook));
    let unit_library = Arc::new(UnitLibrary::new());
    let handler = ToolHandler::new(workbook, unit_library);

    // List tables should show all sheets
    let result = handler.handle_tool_call("list_tables", None);
    assert_eq!(result.is_error, Some(false));

    if let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] {
        let response: serde_json::Value = serde_json::from_str(text).unwrap();
        let tables = response["tables"].as_array().unwrap();
        assert_eq!(tables.len(), 3);
    }
}

// ============================================================================
// Helpers for the tests below
// ============================================================================

fn handler_for(workbook: Workbook) -> (Arc<Mutex<Workbook>>, ToolHandler) {
    let workbook = Arc::new(Mutex::new(workbook));
    let handler = ToolHandler::new(Arc::clone(&workbook), Arc::new(UnitLibrary::new()));
    (workbook, handler)
}

/// Call a tool with JSON arguments; Ok(parsed result) or Err(error text).
fn call(
    handler: &ToolHandler,
    name: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let map: HashMap<String, serde_json::Value> = serde_json::from_value(args).unwrap();
    let result = handler.handle_tool_call(name, Some(map));
    let unicel_lib::mcp::ToolContent::Text { text } = &result.content[0] else {
        panic!("Expected text content");
    };
    if result.is_error == Some(true) {
        Err(text.clone())
    } else {
        Ok(serde_json::from_str(text).unwrap())
    }
}

fn ok(handler: &ToolHandler, name: &str, args: serde_json::Value) -> serde_json::Value {
    call(handler, name, args).unwrap_or_else(|e| panic!("{name} failed: {e}"))
}

fn read_value(handler: &ToolHandler, cell_ref: &str) -> serde_json::Value {
    ok(handler, "read_cell", json!({ "cell_ref": cell_ref }))["value"].clone()
}

// ============================================================================
// Defect 1: formulas are evaluated, dependents recalculated, files recalculated
// ============================================================================

#[test]
fn written_formula_is_evaluated_and_dependents_follow() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": 2, "unit": "m"}),
    );
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "B2", "value": 3, "unit": "m"}),
    );

    let written = ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "C1", "value": "=A1+B2"}),
    );
    assert_eq!(written["cell"]["value"], 5.0);
    assert_eq!(read_value(&handler, "C1"), 5.0);
    let cell = ok(&handler, "read_cell", json!({"cell_ref": "C1"}));
    assert_eq!(cell["unit"]["canonical"], "m");
    assert_eq!(cell["formula"], "=A1+B2");

    // A chain of dependents updates when the input changes.
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "D1", "value": "=C1*2"}),
    );
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": 10, "unit": "m"}),
    );
    assert_eq!(read_value(&handler, "C1"), 13.0);
    assert_eq!(read_value(&handler, "D1"), 26.0);
}

#[test]
fn formula_reading_a_named_cell_on_another_sheet_is_recalculated() {
    let mut workbook = Workbook::new("Test");
    workbook.add_sheet_with_name("Inputs").unwrap();
    workbook
        .get_sheet_mut(1)
        .unwrap()
        .set(CellAddr::new("A", 1), Cell::new(4.0, Unit::dimensionless()))
        .unwrap();
    workbook
        .set_named_range("rate", 1, CellAddr::new("A", 1))
        .unwrap();
    let (_, handler) = handler_for(workbook);

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "B1", "value": "=rate*10"}),
    );
    assert_eq!(read_value(&handler, "B1"), 40.0);

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": 5, "sheet_name": "Inputs"}),
    );
    assert_eq!(read_value(&handler, "B1"), 50.0);
}

#[test]
fn rejected_formula_leaves_the_sheet_unchanged() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": "=B1+1"}),
    );
    let error = call(
        &handler,
        "write_cell",
        json!({"cell_ref": "B1", "value": "=A1+1"}),
    )
    .unwrap_err();
    assert!(error.contains("B1"), "{error}");
    assert!(call(&handler, "read_cell", json!({"cell_ref": "B1"})).is_err());
}

#[test]
fn server_recalculates_every_sheet_when_it_opens_a_file() {
    use unicel_lib::formats::json::WorkbookFile;

    let dir = std::env::temp_dir().join(format!("unicel-mcp-open-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("open.usheet");

    // A file whose formula cells hold no computed value.
    let mut workbook = Workbook::new("Saved");
    workbook.add_sheet_with_name("Second").unwrap();
    for index in 0..2 {
        let sheet = workbook.get_sheet_mut(index).unwrap();
        sheet
            .set(
                CellAddr::new("A", 1),
                Cell::new(21.0, Unit::dimensionless()),
            )
            .unwrap();
        sheet
            .set(CellAddr::new("B", 1), Cell::with_formula("=A1*2"))
            .unwrap();
    }
    WorkbookFile::from_workbook(&workbook)
        .save_to_file(&path)
        .unwrap();

    let mut server = McpServer::open(&path, UnitLibrary::new()).unwrap();
    let mut output = Vec::new();
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_cell","arguments":{"cell_ref":"B1"}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_cell","arguments":{"cell_ref":"B1","sheet_name":"Second"}}}"#,
    ]
    .join("\n");
    server.serve(input.as_bytes(), &mut output).unwrap();
    let lines: Vec<serde_json::Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for line in &lines[1..] {
        let text = line["result"]["content"][0]["text"].as_str().unwrap();
        let cell: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(cell["value"], 42.0, "{cell}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

// ============================================================================
// Defect 2: text is read as the app reads typed input
// ============================================================================

#[test]
fn text_values_are_parsed_like_typed_input() {
    let (_, handler) = handler_for(Workbook::new("Test"));

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": "5 m"}),
    );
    let cell = ok(&handler, "read_cell", json!({"cell_ref": "A1"}));
    assert_eq!(cell["value"], 5.0);
    assert_eq!(cell["unit"]["canonical"], "m");
    assert_eq!(cell["unit"]["dimension"], "Length");

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A2", "value": "$15"}),
    );
    let cell = ok(&handler, "read_cell", json!({"cell_ref": "A2"}));
    assert_eq!(cell["value"], 15.0);
    assert_eq!(cell["unit"]["canonical"], "$");

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A3", "value": "15%"}),
    );
    let cell = ok(&handler, "read_cell", json!({"cell_ref": "A3"}));
    assert_eq!(cell["value"], 0.15);
    assert_eq!(cell["unit"]["canonical"], "%");

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A4", "value": "=A1*2"}),
    );
    assert_eq!(read_value(&handler, "A4"), 10.0);

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A5", "value": "Hello"}),
    );
    assert_eq!(read_value(&handler, "A5"), "Hello");

    // The typed form still works, and a unit only goes with a number.
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A6", "value": 3, "unit": "USD/hr"}),
    );
    let cell = ok(&handler, "read_cell", json!({"cell_ref": "A6"}));
    assert_eq!(cell["unit"]["canonical"], "USD/hr");
    assert!(call(
        &handler,
        "write_cell",
        json!({"cell_ref": "A7", "value": "3", "unit": "m"})
    )
    .is_err());
    assert!(call(
        &handler,
        "write_cell",
        json!({"cell_ref": "A7", "value": 3, "unit": "nope"})
    )
    .is_err());

    // null clears a cell.
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A5", "value": null}),
    );
    assert_eq!(read_value(&handler, "A5"), serde_json::Value::Null);
}

// ============================================================================
// Defect 3: save_workbook
// ============================================================================

#[test]
fn save_workbook_writes_the_changes_to_the_file() {
    use unicel_lib::formats::json::WorkbookFile;

    let dir = std::env::temp_dir().join(format!("unicel-mcp-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let start = dir.join("start.usheet");
    WorkbookFile::from_workbook(&Workbook::new("Start"))
        .save_to_file(&start)
        .unwrap();

    let workbook = Arc::new(Mutex::new(Workbook::new("Start")));
    let handler = ToolHandler::new(Arc::clone(&workbook), Arc::new(UnitLibrary::new()))
        .with_file_path(Some(start.clone()));
    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": "12 kg"}),
    );

    // No path: the start file.
    let saved = ok(&handler, "save_workbook", json!({}));
    assert_eq!(saved["path"], start.display().to_string());
    let reloaded = WorkbookFile::load_from_file(&start)
        .unwrap()
        .to_workbook()
        .unwrap();
    let cell = reloaded.active_sheet().get(&CellAddr::new("A", 1)).unwrap();
    assert_eq!(cell.as_number(), Some(12.0));
    assert_eq!(cell.storage_unit().canonical(), "kg");

    // An explicit path saves there.
    let other = dir.join("other.usheet");
    ok(
        &handler,
        "save_workbook",
        json!({"path": other.display().to_string()}),
    );
    assert!(other.exists());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_workbook_without_a_file_is_an_error() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    let error = call(&handler, "save_workbook", json!({})).unwrap_err();
    assert!(error.contains("path"), "{error}");
}

#[test]
fn write_tools_say_changes_are_unsaved_until_save_workbook() {
    for tool in get_tool_definitions() {
        if tool.name.starts_with("write_") {
            assert!(
                tool.description.contains("until save_workbook"),
                "{} does not mention save_workbook",
                tool.name
            );
        }
    }
}

// ============================================================================
// Defect 4: read_range and write_range
// ============================================================================

#[test]
fn write_range_then_read_range() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    let written = ok(
        &handler,
        "write_range",
        json!({
            "range": "A1:B3",
            "values": [
                ["Item", "Cost"],
                ["Rent", {"value": 1200, "unit": "USD"}],
                [null, "=B2*2"]
            ]
        }),
    );
    assert_eq!(written["cells_written"], 6);

    let range = ok(&handler, "read_range", json!({"range": "A1:B3"}));
    assert_eq!(range["row_count"], 3);
    assert_eq!(range["col_count"], 2);
    let cells = range["cells"].as_array().unwrap();
    let refs: Vec<&str> = cells
        .iter()
        .map(|c| c["cell_ref"].as_str().unwrap())
        .collect();
    assert_eq!(refs, ["A1", "B1", "A2", "B2", "A3", "B3"]);
    assert_eq!(cells[3]["value"], 1200.0);
    assert_eq!(cells[3]["unit"]["canonical"], "USD");
    assert_eq!(
        cells[5]["value"], 2400.0,
        "formula evaluated after the batch"
    );

    // A range that only partly holds cells returns the stored ones.
    let part = ok(&handler, "read_range", json!({"range": "B2:C10"}));
    assert_eq!(part["cells"].as_array().unwrap().len(), 2);
}

#[test]
fn write_range_shape_and_value_errors_write_nothing() {
    let (workbook, handler) = handler_for(Workbook::new("Test"));
    assert!(call(
        &handler,
        "write_range",
        json!({"range": "A1:B2", "values": [[1, 2]]})
    )
    .is_err());
    assert!(call(
        &handler,
        "write_range",
        json!({"range": "A1:B2", "values": [[1, 2], [3]]})
    )
    .is_err());
    let error = call(
        &handler,
        "write_range",
        json!({"range": "A1:B1", "values": [[1, {"value": 2, "unit": "bogus"}]]}),
    )
    .unwrap_err();
    assert!(error.starts_with("B1:"), "{error}");
    let error = call(
        &handler,
        "write_range",
        json!({"range": "A1:B1", "values": [["=1+1", "=B1+1"]]}),
    )
    .unwrap_err();
    assert!(error.contains("B1"), "{error}");
    assert_eq!(workbook.lock().unwrap().active_sheet().cell_count(), 0);
}

// ============================================================================
// Defect 5: sheet_name
// ============================================================================

#[test]
fn sheet_name_selects_the_sheet() {
    let mut workbook = Workbook::new("Test");
    workbook.add_sheet_with_name("Data").unwrap();
    let (workbook, handler) = handler_for(workbook);

    ok(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": 7, "sheet_name": "Data"}),
    );
    {
        let workbook = workbook.lock().unwrap();
        assert!(workbook
            .active_sheet()
            .get(&CellAddr::new("A", 1))
            .is_none());
        assert_eq!(
            workbook
                .get_sheet(1)
                .unwrap()
                .get(&CellAddr::new("A", 1))
                .unwrap()
                .as_number(),
            Some(7.0)
        );
    }
    let cell = ok(
        &handler,
        "read_cell",
        json!({"cell_ref": "A1", "sheet_name": "Data"}),
    );
    assert_eq!(cell["value"], 7.0);
    assert!(call(&handler, "read_cell", json!({"cell_ref": "A1"})).is_err());

    let structure = ok(
        &handler,
        "get_sheet_structure",
        json!({"sheet_name": "Data"}),
    );
    assert_eq!(structure["sheet_name"], "Data");
    assert_eq!(structure["used_cells"], 1);
    let range = ok(
        &handler,
        "read_range",
        json!({"range": "A1:A1", "sheet_name": "Data"}),
    );
    assert_eq!(range["cells"].as_array().unwrap().len(), 1);

    let error = call(
        &handler,
        "read_cell",
        json!({"cell_ref": "A1", "sheet_name": "Nope"}),
    )
    .unwrap_err();
    assert!(
        error.contains("Nope") && error.contains("'Sheet1'") && error.contains("'Data'"),
        "{error}"
    );
    assert!(call(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": 1, "sheet_name": "Nope"})
    )
    .is_err());
}

// ============================================================================
// Defect 6: conversions go through the engine
// ============================================================================

#[test]
fn convert_value_handles_compound_units_and_currency_signs() {
    let (_, handler) = handler_for(Workbook::new("Test"));

    let result = ok(
        &handler,
        "convert_value",
        json!({"value": 10, "from_unit": "USD/hr", "to_unit": "USD/month"}),
    );
    assert!((result["converted"]["value"].as_f64().unwrap() - 7300.0).abs() < 1e-6);
    assert!((result["conversion_rate"].as_f64().unwrap() - 730.0).abs() < 1e-9);

    let result = ok(
        &handler,
        "convert_value",
        json!({"value": 100, "from_unit": "$", "to_unit": "EUR"}),
    );
    assert!(result["converted"]["value"].as_f64().unwrap() > 0.0);

    let result = ok(
        &handler,
        "convert_value",
        json!({"value": 1, "from_unit": "ft^2", "to_unit": "m^2"}),
    );
    assert!((result["converted"]["value"].as_f64().unwrap() - 0.09290304).abs() < 1e-6);

    let error = call(
        &handler,
        "convert_value",
        json!({"value": 1, "from_unit": "m", "to_unit": "s"}),
    )
    .unwrap_err();
    assert!(
        error.contains("Length") && error.contains("Time"),
        "{error}"
    );
}

#[test]
fn conversion_rate_is_a_number_for_zero_and_a_formula_for_offsets() {
    let (_, handler) = handler_for(Workbook::new("Test"));

    let result = ok(
        &handler,
        "convert_value",
        json!({"value": 0, "from_unit": "m", "to_unit": "ft"}),
    );
    assert_eq!(result["converted"]["value"], 0.0);
    assert!((result["conversion_rate"].as_f64().unwrap() - 3.28084).abs() < 1e-4);

    let result = ok(
        &handler,
        "convert_value",
        json!({"value": 100, "from_unit": "C", "to_unit": "F"}),
    );
    assert!((result["converted"]["value"].as_f64().unwrap() - 212.0).abs() < 1e-9);
    assert!(result.get("conversion_rate").is_none());
    assert_eq!(result["conversion_formula"], "F = C × 1.8 + 32");

    let rate = ok(
        &handler,
        "get_conversion_rate",
        json!({"from_unit": "C", "to_unit": "F"}),
    );
    assert_eq!(rate["linear"], false);
    assert!(rate.get("rate").is_none());
    assert_eq!(rate["formula"], "F = C × 1.8 + 32");

    let rate = ok(
        &handler,
        "get_conversion_rate",
        json!({"from_unit": "USD/hr", "to_unit": "USD/month"}),
    );
    assert_eq!(rate["linear"], true);
    assert!((rate["rate"].as_f64().unwrap() - 730.0).abs() < 1e-9);
}

// ============================================================================
// Defects 7 and 8: one cell shape, library units, stable dimension names
// ============================================================================

#[test]
fn compatible_units_come_from_the_library() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    let result = ok(&handler, "list_compatible_units", json!({"unit": "hr"}));
    assert_eq!(result["dimension"], "Time");
    let units: Vec<&str> = result["compatible_units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u.as_str().unwrap())
        .collect();
    // `quarter` was missing from the old hard-coded list.
    assert!(units.contains(&"quarter"), "{units:?}");
    let library = UnitLibrary::new();
    let expected: Vec<&str> = library
        .symbols()
        .filter(|s| {
            library.get(s).unwrap().dimension().exponents()
                == library.get("hr").unwrap().dimension().exponents()
        })
        .collect();
    assert_eq!(units, expected);
}

#[test]
fn dimensions_are_stable_names_not_debug_output() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    let result = ok(&handler, "validate_unit", json!({"unit": "m/s^2"}));
    assert_eq!(result["dimension"], "Length/Time^2");
    let result = ok(&handler, "validate_unit", json!({"unit": "USD"}));
    assert_eq!(result["dimension"], "Currency");
    let result = ok(&handler, "list_compatible_units", json!({"unit": "m"}));
    assert_eq!(result["dimension"], "Length");
}

// ============================================================================
// Defect 10: typed arguments
// ============================================================================

#[test]
fn bad_arguments_are_one_clear_error_naming_the_field() {
    let (_, handler) = handler_for(Workbook::new("Test"));
    let error = call(&handler, "read_cell", json!({})).unwrap_err();
    assert_eq!(error, "Invalid params: missing field `cell_ref`");
    let error = call(
        &handler,
        "convert_value",
        json!({"value": "ten", "from_unit": "m", "to_unit": "ft"}),
    )
    .unwrap_err();
    assert!(
        error.starts_with("Invalid params: field `value`"),
        "{error}"
    );
    let error = call(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": 1, "sheet": "x"}),
    )
    .unwrap_err();
    assert!(error.contains("unknown field `sheet`"), "{error}");
    // `true` is a boolean value now; a list still is not a value.
    let error = call(
        &handler,
        "write_cell",
        json!({"cell_ref": "A1", "value": [1]}),
    )
    .unwrap_err();
    assert!(
        error.contains("expected a number, text, a boolean or null"),
        "{error}"
    );
}

#[test]
fn a_poisoned_workbook_lock_is_a_tool_error() {
    let (workbook, handler) = handler_for(Workbook::new("Test"));
    let poisoner = Arc::clone(&workbook);
    let _ = std::thread::spawn(move || {
        let _guard = poisoner.lock().unwrap();
        panic!("poison the lock");
    })
    .join();
    assert!(workbook.is_poisoned());
    let error = call(&handler, "list_tables", json!({})).unwrap_err();
    assert!(error.contains("unavailable"), "{error}");
}
