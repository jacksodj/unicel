# Unicel MCP Server

The Unicel MCP Server exposes Unicel workbook operations via the Model Context Protocol (MCP), allowing LLMs and AI agents to interact with unit-aware spreadsheets.

## Overview

The MCP server implements the JSON-RPC 2.0 protocol over STDIO, making it compatible with MCP clients like Claude Desktop, IDEs with MCP support, or custom MCP clients.

## Building

The standalone binary is deliberately not declared in `src-tauri/Cargo.toml`, so Tauri does not bundle it with the app. `src-tauri/src/standalone/mcp-server.rs` is a thin wrapper: it sets up logging to stderr and calls `unicel_lib::mcp::run_stdio`; all the server logic is in the library (`src-tauri/src/mcp/`), where it is compiled and tested. (`tests/mcp_protocol.rs` also compiles the wrapper as a module, so it keeps building.) To build the binary, add this to `src-tauri/Cargo.toml` locally:

```toml
[[bin]]
name = "unicel-mcp-server"
path = "src/standalone/mcp-server.rs"
```

then:

```bash
cargo build --bin unicel-mcp-server
```

The binary will be located at: `target/debug/unicel-mcp-server`

## Usage

### Starting the Server

```bash
# Start with an empty workbook (save_workbook then needs a path)
./target/debug/unicel-mcp-server

# Serve a workbook file
./target/debug/unicel-mcp-server path/to/workbook.usheet
```

With a file that exists, the server loads it and recalculates every sheet, as the desktop app does when it opens a file. A file that cannot be read stops the server with an error (it does not fall back to an empty workbook that it could later save over the file). A path that does not exist yet starts an empty workbook that `save_workbook` creates there.

The server reads JSON-RPC requests from stdin, one per line, and writes responses to stdout. Logs are written to stderr.

### Changes are in memory until saved

The server works on its own copy of the workbook. Writes change that copy only; nothing reaches the file until `save_workbook` is called. A desktop app with the same file open does not see the changes, and the server does not see the app's.

### Environment Variables

- `RUST_LOG` - Set logging level (e.g., `RUST_LOG=debug`)

## Shared shapes

### Cell

`read_cell` returns this shape; `read_range`, `write_cell` and the `unicel://sheet/{name}` resource use it for every cell.

```json
{
  "cell_ref": "A1",
  "value": 100.0,
  "unit": {
    "canonical": "USD",
    "dimension": "Currency",
    "display": "USD"
  },
  "formula": null,
  "warnings": [],
  "is_empty": false,
  "is_number": true,
  "is_text": false,
  "is_error": false
}
```

`value` is a number, a string, `null` for an empty cell, or `{"error": "message"}` for a formula in error. A formula cell carries its computed value and unit and its `formula` text.

### Dimension

`dimension` (in cells, `list_compatible_units`, `validate_unit` and the unit catalog) is a stable text form, not a Rust type:

- Base dimensions: `Length`, `Mass`, `Time`, `Currency`, `Temperature`, `DigitalStorage`. A custom dimension is its own name (`apples`, `%`, `Tok`).
- Positive powers are joined with `*`; each negative power follows a `/`; a power other than 1 is written `^n`: `Length/Time`, `Length^2`, `Length*Mass/Time^2`, `1/Time`.
- Within each side the order is always Length, Mass, Time, Currency, Temperature, DigitalStorage, then custom names alphabetically (`USD/GB/month` is `Currency/Time/DigitalStorage`).
- A unit whose dimensions cancel, or no unit, is `dimensionless`.

### Cell values for writing

`write_cell` and `write_range` accept:

- a JSON number, with an optional `unit` (`write_cell`'s `unit` field, or `{"value": 3, "unit": "USD/hr"}` in `write_range`), read with the strict unit parser, so an unknown unit is an error;
- text, read exactly as if typed into a cell in the app: `"5 m"` is 5 metres, `"$15"` 15 dollars, `"15%"` 0.15 in `%`, `"USD 100"` 100 USD, `"=A1*2"` a formula, anything else text (unknown units in typed text become custom units, as in the app). Inline label definitions (`rate: 0.15`) are not supported through MCP;
- `null` (or `""`) for an empty cell.

After a write the server recalculates the written sheet, then every other sheet, so formulas and everything that depends on the written cells are current.

## Available Tools

Tool errors (bad arguments, an unknown sheet, an invalid unit, ...) are tool results with `"isError": true` and a one-line message as the text content. Arguments are checked strictly: a missing, mistyped or unknown field gives `Invalid params: missing field `cell_ref``, `Invalid params: field `value`: invalid type: ...` or `Invalid params: unknown field `x`, expected ...`.

Every tool that takes `sheet_name` uses the named sheet, or the active sheet when it is left out. An unknown name is an error that lists the sheets (`Unknown sheet 'X'. Available sheets: 'Sheet1', 'Data'`).

### Read Tools

#### `read_cell`
Read a single cell with full metadata.

**Parameters:**
- `cell_ref` (string, required): Cell reference (e.g., "A1", "B5")
- `sheet_name` (string, optional)

**Returns:** the cell shape above. A cell with nothing stored is an error.

#### `read_range`
Read every stored cell of a rectangular range.

**Parameters:**
- `range` (string, required): e.g. "A1:C10" (corners in either order); a single reference is a 1x1 range
- `sheet_name` (string, optional)

**Returns:**
```json
{
  "range": "A1:C10",
  "sheet_name": "Sheet1",
  "row_count": 10,
  "col_count": 3,
  "cell_count": 2,
  "cells": [ {"cell_ref": "A1", "...": "cell shape"}, {"cell_ref": "B1", "...": "cell shape"} ]
}
```
Cells come in row-major order; addresses with nothing stored are left out.

#### `get_sheet_structure`
Get the structure of a sheet including used cells.

**Parameters:**
- `sheet_name` (string, optional)

**Returns:**
```json
{
  "sheet_name": "Sheet1",
  "used_cells": 10,
  "cell_references": ["A1", "B1", "A2", "..."]
}
```
References are in row-major order.

#### `list_tables`
List all sheets (tables) in the workbook.

**Parameters:** None

**Returns:**
```json
{
  "tables": [
    {"name": "Sheet1", "cell_count": 10},
    {"name": "Sheet2", "cell_count": 5}
  ],
  "active_sheet": "Sheet1"
}
```

### Write Tools

Changes are kept in memory until `save_workbook` is called.

#### `write_cell`
Write a value or formula to a single cell, then recalculate.

**Parameters:**
- `cell_ref` (string, required): Cell reference (e.g., "A1")
- `value` (number, string or null, required): see "Cell values for writing"
- `unit` (string, optional): Unit of a numeric value (e.g., "USD", "m", "USD/hr"); only allowed with a number
- `sheet_name` (string, optional)

**Examples:**
```json
{"cell_ref": "A1", "value": 100, "unit": "USD"}
{"cell_ref": "A2", "value": "5 m"}
{"cell_ref": "B1", "value": "Hello"}
{"cell_ref": "C1", "value": "=A1 * 2"}
```

**Returns:**
```json
{
  "success": true,
  "cell_ref": "C1",
  "sheet_name": "Sheet1",
  "cell": {"cell_ref": "C1", "value": 200.0, "...": "cell shape, after recalculation"},
  "saved": false
}
```

A formula that does not parse, or that would make a circular reference, is an error and leaves the cell as it was.

#### `write_range`
Write a rectangular range in one call, then recalculate once.

**Parameters:**
- `range` (string, required): e.g. "A1:C3"
- `values` (array of arrays, required): one array per row of the range, top to bottom, each with one value per column. Each value is any form `write_cell` accepts, or `{"value": number, "unit": "..."}`.
- `sheet_name` (string, optional)

**Example:**
```json
{"range": "A1:B2", "values": [["Item", "Cost"], ["Rent", {"value": 1200, "unit": "USD"}]]}
```

**Returns:**
```json
{"success": true, "range": "A1:B2", "sheet_name": "Sheet1", "cells_written": 4, "saved": false}
```

If the shape of `values` does not match the range, or any value is rejected, nothing is written.

#### `save_workbook`
Save the workbook with every change made through the server, as a `.usheet` file (the same JSON format the app saves).

**Parameters:**
- `path` (string, optional): File to write. Defaults to the file the server was started with; without one, leaving out `path` is an error. After a save to a new path, later saves default to that path.

**Returns:**
```json
{"success": true, "path": "path/to/workbook.usheet"}
```

### Conversion Tools

Units are read with the strict unit parser (simple and compound: `m`, `$`, `USD/hr`, `ft^2`, `kg*m/s^2`) and must have the same dimension. Values convert as `=CONVERT` and display conversion do: through the display conversion (plain symbols, the currency signs `$`, `€` and `£`, compound units term by term, with a month of 730 hours in rates), then through the compound conversion `CONVERT` uses.

#### `convert_value`
Convert a value from one unit to another.

**Parameters:**
- `value` (number, required): Value to convert
- `from_unit` (string, required): Source unit (e.g., "USD", "m", "USD/hr")
- `to_unit` (string, required): Target unit (e.g., "EUR", "ft", "USD/month")

**Returns:**
```json
{
  "original": {"value": 10, "unit": "USD/hr"},
  "converted": {"value": 7300.0, "unit": "USD/month"},
  "conversion_rate": 730.0
}
```

`conversion_rate` is how many target units one source unit is (also for a value of 0). A conversion with an offset (temperature) has no single rate: it has `"conversion_formula": "F = C × 1.8 + 32"` instead of `conversion_rate`.

#### `get_conversion_rate`
Get the conversion rate between two units.

**Parameters:**
- `from_unit` (string, required): Source unit
- `to_unit` (string, required): Target unit

**Returns:**
```json
{
  "from_unit": "USD",
  "to_unit": "EUR",
  "linear": true,
  "rate": 0.92,
  "formula": "1 USD = 0.92 EUR"
}
```

For an offset conversion `linear` is `false`, there is no `rate`, and `formula` describes the conversion (`"F = C × 1.8 + 32"`).

#### `list_compatible_units`
List the unit library's symbols with the same dimension as a unit.

**Parameters:**
- `unit` (string, required): Unit to check compatibility for

**Returns:**
```json
{
  "unit": "m",
  "dimension": "Length",
  "compatible_units": ["cm", "ft", "in", "km", "m", "mi", "mm", "yd", "..."],
  "count": 8
}
```

The list comes from the unit library, sorted. The library holds simple units only, so a compound unit (`m/s`) has no compatible library symbols.

#### `validate_unit`
Validate if a unit is recognized.

**Parameters:**
- `unit` (string, required): Unit string to validate

**Returns:**
```json
{
  "valid": true,
  "input": "m",
  "canonical": "m",
  "dimension": "Length"
}
```

An unknown unit is `{"valid": false, "input": "...", "error": "..."}` (a successful tool result).

### Schema Tools

#### `get_workbook_metadata`
Get metadata about the entire workbook.

**Parameters:** None

**Returns:**
```json
{
  "name": "My Workbook",
  "sheet_count": 2,
  "sheets": [
    {"name": "Sheet1", "cell_count": 10},
    {"name": "Sheet2", "cell_count": 5}
  ],
  "active_sheet": "Sheet1",
  "display_preference": "AsEntered"
}
```

`display_preference` is `AsEntered`, `Metric` or `Imperial`.

## Resource URIs

The server exposes data via resource URIs (all `application/json`):

- `unicel://workbook` - Workbook metadata, the `get_workbook_metadata` shape
- `unicel://sheet/{sheet_name}` - `{"sheet_name", "cell_count", "cells"}`, every stored cell in the cell shape, in row-major order
- `unicel://units/domains` - `{"unit_count", "units", "domains"}`: every symbol of the unit library, sorted, and the same symbols grouped by dimension (`{"Length": ["cm", "ft", ...], ...}`)

## Supported Units

The server uses the app's unit library; read `unicel://units/domains` for the full list. It covers length, mass, time (including the rate periods `month`, `quarter` and `year`), temperature (with offset conversion), currency (USD, EUR, GBP at fixed rates; `$`, `€` and `£` as signs) and digital storage (bytes and bits); token counts (`Tok`, `MTok`) are their own dimension.

## Integration with Claude Desktop

Add to your Claude Desktop MCP configuration (`~/Library/Application Support/Claude/claude_desktop_config.json` on macOS):

```json
{
  "mcpServers": {
    "unicel": {
      "command": "/path/to/unicel/target/debug/unicel-mcp-server",
      "args": ["/path/to/your/workbook.usheet"]
    }
  }
}
```

Then Claude can use tools like:
- "Read cell A1 from the spreadsheet"
- "Write 100 USD to cell B5"
- "Convert 50 meters to feet"
- "List all sheets in the workbook"

## Example Workflow

```bash
# Send a session to the server (one JSON-RPC message per line)
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' \
  '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_cell","arguments":{"cell_ref":"A1"}}}' \
  | ./target/debug/unicel-mcp-server examples/construction_estimator.usheet
```

## Protocol Details

The server implements:
- **Protocol Version**: MCP 2024-11-05
- **Transport**: STDIO (JSON-RPC 2.0, one message per line)
- **Capabilities**: Tools and Resources
- **Methods**: `initialize`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read`

Field names follow the MCP schema: `inputSchema`, `isError`, `mimeType`, `listChanged`, `protocolVersion`, `serverInfo`.

### Initialization Sequence

1. Client sends `initialize` request
2. Server responds with capabilities
3. Client sends the `notifications/initialized` notification (the older name `initialized` is accepted too)
4. Client can now call tools and read resources

### Notifications

A message without an `id` is a notification and gets no response, whatever its method (unknown notifications are ignored). A message with `"id": null` is a request and is answered.

## Error Handling

Protocol errors are JSON-RPC error responses:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "error": {
    "code": -32601,
    "message": "Method not found: foo"
  }
}
```

Error codes:
- `-32700`: Parse error (the line is not JSON; `id` is `null`)
- `-32600`: Invalid request (valid JSON that is not a JSON-RPC 2.0 request, or a `tools/*` or `resources/*` request before `initialize`)
- `-32601`: Method not found
- `-32602`: Invalid params (malformed `initialize`, `tools/call` or `resources/read` params, unknown resource URI)
- `-32603`: Internal error

Errors inside a tool (bad arguments, unknown sheet, invalid unit) are not protocol errors: they are tool results with `"isError": true`.

## Not Implemented

These tools from the [tool design](./MCP_TOOL_DESIGN.md) are not built and are not advertised: `query_table` (needs SQL over sheets), `append_row`, `update_row` and `delete_row` (need table and column schemas, which the core does not have yet).

## Development

### Running Tests

```bash
cargo test --lib mcp
cargo test --test mcp_integration   # tools
cargo test --test mcp_protocol      # JSON-RPC over the server loop
```

### Debugging

Set `RUST_LOG=debug` to see detailed logs:

```bash
RUST_LOG=debug ./target/debug/unicel-mcp-server
```

### Adding New Tools

1. Define the tool in `src/mcp/tools.rs` using the `define_*()` pattern and add it to `get_tool_definitions()`
2. Add an argument struct in `src/mcp/args.rs` and a `handle_*()` method in `ToolHandler` that reads it with `parse_args`
3. Build any cell, sheet or workbook JSON with `src/mcp/serialize.rs`
4. Register it in the `handle_tool_call()` match statement
5. Update this documentation

## See Also

- [MCP Tool Design](./MCP_TOOL_DESIGN.md) - Detailed tool specifications
- [Model Context Protocol](https://modelcontextprotocol.io/) - Official MCP documentation
- [Unit Aware Spreadsheet Design](https://github.com/jacksodj/unicel/blob/main/requirements/Unit%20Aware%20Spreadsheet%20Design.md) - Unicel design document
