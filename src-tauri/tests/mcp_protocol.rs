// MCP protocol tests: feed JSON-RPC lines to the server loop and check the
// exact sequence of responses.

use serde_json::{json, Value};
use unicel_lib::core::{units::UnitLibrary, workbook::Workbook};
use unicel_lib::mcp::McpServer;

// The standalone binary is not a cargo target (see docs/MCP_SERVER.md);
// compiling it here as a module keeps it building against the library.
#[path = "../src/standalone/mcp-server.rs"]
#[allow(dead_code)]
mod standalone;

/// Run the server over the given lines and return each output line parsed.
fn exchange(lines: &[&str]) -> Vec<Value> {
    let mut server = McpServer::new(Workbook::new("Test"), UnitLibrary::new());
    let input = lines.join("\n");
    let mut output = Vec::new();
    server.serve(input.as_bytes(), &mut output).unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}"#;

/// The parsed JSON inside a tools/call result's text content.
fn tool_payload(response: &Value) -> Value {
    serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn full_session_gives_the_expected_responses_in_order() {
    let responses = exchange(&[
        INITIALIZE,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"write_cell","arguments":{"cell_ref":"A1","value":"5 m"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"write_cell","arguments":{"cell_ref":"B1","value":"=A1*2"}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_cell","arguments":{"cell_ref":"B1"}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"no/such/method"}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"#,
        "",
        r#"{"jsonrpc":"2.0","id":8,"method":"ping"}"#,
    ]);

    // One response per request; the notification and the blank line give none.
    let ids: Vec<Value> = responses.iter().map(|r| r["id"].clone()).collect();
    assert_eq!(
        ids,
        [
            json!(1),
            json!(2),
            json!(3),
            json!(4),
            json!(5),
            json!(6),
            Value::Null,
            json!(8)
        ]
    );
    for response in &responses {
        assert_eq!(response["jsonrpc"], "2.0");
    }

    // initialize
    assert_eq!(responses[0]["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(
        responses[0]["result"]["serverInfo"]["name"],
        "unicel-mcp-server"
    );
    assert_eq!(
        responses[0]["result"]["capabilities"]["tools"],
        json!({"listChanged": false})
    );

    // tools/list
    let tools = responses[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "save_workbook"));
    assert!(tools.iter().all(|t| t["inputSchema"].is_object()));

    // write, then read the evaluated formula
    assert_eq!(responses[2]["result"]["isError"], false);
    assert_eq!(
        tool_payload(&responses[2])["cell"]["unit"]["canonical"],
        "m"
    );
    assert_eq!(responses[3]["result"]["isError"], false);
    let cell = tool_payload(&responses[4]);
    assert_eq!(cell["value"], 10.0);
    assert_eq!(cell["unit"]["canonical"], "m");
    assert_eq!(cell["unit"]["dimension"], "Length");

    // unknown method, then malformed JSON
    assert_eq!(responses[5]["error"]["code"], -32601);
    assert!(responses[5].get("result").is_none());
    assert_eq!(responses[6]["error"]["code"], -32700);

    // ping
    assert_eq!(responses[7]["result"], json!({}));
}

#[test]
fn notifications_produce_no_output() {
    let responses = exchange(&[
        INITIALIZE,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","method":"initialized"}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#,
        // A notification for a method the server does not know is ignored too.
        r#"{"jsonrpc":"2.0","method":"tools/list"}"#,
    ]);
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 1);
}

#[test]
fn requests_before_initialize_are_invalid_requests() {
    let responses = exchange(&[
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_cell","arguments":{"cell_ref":"A1"}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"bogus"}"#,
    ]);
    assert_eq!(responses.len(), 3);
    assert_eq!(responses[0]["error"]["code"], -32600);
    assert_eq!(responses[1]["error"]["code"], -32600);
    assert_eq!(responses[2]["error"]["code"], -32601);
}

#[test]
fn malformed_requests_get_standard_errors() {
    let responses = exchange(&[
        "not json",
        r#"{"jsonrpc":"2.0","id":9}"#,
        r#"{"jsonrpc":"1.0","id":10,"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#,
    ]);
    assert_eq!(responses.len(), 4);
    assert_eq!(
        responses[0],
        json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}})
    );
    // Valid JSON that is not a request: invalid request, answered to its id.
    assert_eq!(responses[1]["id"], 9);
    assert_eq!(responses[1]["error"]["code"], -32600);
    assert_eq!(responses[2]["id"], 10);
    assert_eq!(responses[2]["error"]["code"], -32600);
    // An explicit null id is a request, not a notification.
    assert_eq!(responses[3]["id"], Value::Null);
    assert_eq!(responses[3]["result"], json!({}));
}

#[test]
fn tool_errors_are_flagged_with_is_error() {
    let responses = exchange(&[
        INITIALIZE,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_cell","arguments":{}}}"#,
    ]);
    assert_eq!(responses[1]["result"]["isError"], true);
    assert_eq!(
        responses[1]["result"]["content"][0]["text"],
        "Invalid params: missing field `cell_ref`"
    );
}

#[test]
fn resources_use_the_shared_shapes() {
    let responses = exchange(&[
        INITIALIZE,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"write_cell","arguments":{"cell_ref":"A1","value":"3 kg"}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"unicel://sheet/Sheet1"}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"unicel://workbook"}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"unicel://units/domains"}}"#,
    ]);
    let resources = responses[2]["result"]["resources"].as_array().unwrap();
    assert!(resources
        .iter()
        .all(|r| r["mimeType"] == "application/json"));

    let read = |i: usize| -> Value {
        let content = &responses[i]["result"]["contents"][0];
        assert_eq!(content["mimeType"], "application/json");
        serde_json::from_str(content["text"].as_str().unwrap()).unwrap()
    };
    let sheet = read(3);
    assert_eq!(sheet["cells"][0]["cell_ref"], "A1");
    assert_eq!(sheet["cells"][0]["unit"]["canonical"], "kg");
    assert_eq!(sheet["cells"][0]["unit"]["dimension"], "Mass");

    let workbook = read(4);
    assert_eq!(workbook["name"], "Test");
    assert_eq!(workbook["display_preference"], "AsEntered");

    let units = read(5);
    let library = UnitLibrary::new();
    let symbols: Vec<&str> = library.symbols().collect();
    assert_eq!(units["units"], json!(symbols));
    assert_eq!(units["unit_count"], symbols.len());
    assert!(units["domains"]["Length"]
        .as_array()
        .unwrap()
        .contains(&json!("m")));
}
