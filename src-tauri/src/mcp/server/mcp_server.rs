// MCP Server Implementation
// Handles JSON-RPC requests, one per line, over any reader and writer
// (STDIO in the standalone binary).

use super::super::document;
use super::super::serialize;
use super::super::tools::{get_tool_definitions, ToolHandler};
use super::super::types::*;
use crate::core::{units::UnitLibrary, workbook::Workbook};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tracing::{debug, error, info, warn};

/// The MCP protocol version this server speaks.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

pub struct McpServer {
    workbook: Arc<Mutex<Workbook>>,
    unit_library: Arc<UnitLibrary>,
    tool_handler: ToolHandler,
    initialized: bool,
}

impl McpServer {
    pub fn new(workbook: Workbook, unit_library: UnitLibrary) -> Self {
        let workbook = Arc::new(Mutex::new(workbook));
        let unit_library = Arc::new(unit_library);
        let tool_handler = ToolHandler::new(Arc::clone(&workbook), Arc::clone(&unit_library));

        Self {
            workbook,
            unit_library,
            tool_handler,
            initialized: false,
        }
    }

    /// Serve the workbook file at `path`, which `save_workbook` then writes
    /// back to by default.
    ///
    /// An existing file is loaded and every sheet recalculated; a file that
    /// cannot be read is an error (the server does not start on an empty
    /// workbook it could later save over the file). A path that does not
    /// exist yet starts an empty workbook that is saved there.
    pub fn open(path: &Path, unit_library: UnitLibrary) -> Result<Self, String> {
        let workbook = if path.exists() {
            let workbook = document::load_workbook(path)?;
            info!("Loaded workbook from {}", path.display());
            workbook
        } else {
            info!(
                "{} does not exist yet; starting an empty workbook that save_workbook will create",
                path.display()
            );
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Untitled");
            Workbook::new(name)
        };
        Ok(Self::new(workbook, unit_library).with_file_path(path.to_path_buf()))
    }

    /// Set the file `save_workbook` writes to when it is given no path.
    pub fn with_file_path(self, path: PathBuf) -> Self {
        let tool_handler =
            ToolHandler::new(Arc::clone(&self.workbook), Arc::clone(&self.unit_library))
                .with_file_path(Some(path));
        Self {
            tool_handler,
            ..self
        }
    }

    /// Serve STDIN and STDOUT until STDIN closes.
    pub fn run(&mut self) -> io::Result<()> {
        let stdin = io::stdin();
        let mut stdout = io::stdout();
        self.serve(stdin.lock(), &mut stdout)
    }

    /// Read JSON-RPC messages, one per line, from `reader` and write each
    /// response as one line to `writer`, until the reader ends.
    /// Notifications get no response.
    pub fn serve<R: BufRead, W: Write>(&mut self, reader: R, writer: &mut W) -> io::Result<()> {
        info!("Starting Unicel MCP Server (MCP {PROTOCOL_VERSION}, JSON-RPC 2.0)");

        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            debug!("Received: {}", line);
            if let Some(response) = self.handle_message(&line) {
                let json = serde_json::to_string(&response)?;
                debug!("Sending: {}", json);
                writeln!(writer, "{}", json)?;
                writer.flush()?;
            }
        }

        info!("MCP Server shutting down");
        Ok(())
    }

    /// Handle one JSON-RPC message (one line of input). Returns the response
    /// to send, or `None` for a notification.
    pub fn handle_message(&mut self, line: &str) -> Option<JsonRpcResponse> {
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(e) => {
                error!("Failed to parse message: {}", e);
                return Some(error_response(None, JsonRpcError::parse_error()));
            }
        };

        // The id, if the message has one, so even a malformed request is
        // answered against it.
        let id = message.get("id").cloned();
        let request: JsonRpcRequest = match serde_json::from_value(message) {
            Ok(request) => request,
            Err(e) => {
                warn!("Invalid request: {}", e);
                return Some(error_response(
                    Some(id.unwrap_or(Value::Null)),
                    JsonRpcError::invalid_request_because(&e.to_string()),
                ));
            }
        };

        if request.is_notification() {
            self.handle_notification(&request);
            return None;
        }
        Some(self.handle_request(request))
    }

    fn handle_notification(&mut self, request: &JsonRpcRequest) {
        match request.method.as_str() {
            "notifications/initialized" | "initialized" => debug!("Client initialized"),
            method => debug!("Ignoring notification: {}", method),
        }
    }

    fn handle_request(&mut self, request: JsonRpcRequest) -> JsonRpcResponse {
        if request.jsonrpc != "2.0" {
            return error_response(request.id, JsonRpcError::invalid_request());
        }

        let needs_initialize = matches!(
            request.method.as_str(),
            "tools/list" | "tools/call" | "resources/list" | "resources/read"
        );
        if needs_initialize && !self.initialized {
            warn!("{} before initialize", request.method);
            return error_response(
                request.id,
                JsonRpcError::invalid_request_because(
                    "server not initialized: send initialize first",
                ),
            );
        }

        let result = match request.method.as_str() {
            "initialize" => self.handle_initialize(request.params),
            "ping" => Ok(json!({})),
            "tools/list" => self.handle_list_tools(),
            "tools/call" => self.handle_call_tool(request.params),
            "resources/list" => self.handle_list_resources(),
            "resources/read" => self.handle_read_resource(request.params),
            method => {
                warn!("Unknown method: {}", method);
                Err(JsonRpcError::method_not_found(method))
            }
        };

        match result {
            Ok(result) => JsonRpcResponse {
                jsonrpc: "2.0".to_string(),
                id: request.id,
                result: Some(result),
                error: None,
            },
            Err(error) => error_response(request.id, error),
        }
    }

    fn handle_initialize(&mut self, params: Option<Value>) -> Result<Value, JsonRpcError> {
        let _params: InitializeParams = match params {
            Some(p) => serde_json::from_value(p).map_err(|e| {
                JsonRpcError::invalid_params(&format!("Invalid initialize params: {}", e))
            })?,
            None => return Err(JsonRpcError::invalid_params("Missing initialize params")),
        };

        self.initialized = true;

        let result = InitializeResult {
            protocol_version: PROTOCOL_VERSION.to_string(),
            capabilities: ServerCapabilities {
                tools: Some(ToolsCapability {
                    list_changed: Some(false),
                }),
                resources: Some(ResourcesCapability {
                    list_changed: Some(false),
                    subscribe: Some(false),
                }),
            },
            server_info: ServerInfo {
                name: "unicel-mcp-server".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
        };

        info!("MCP Server initialized");
        to_result(result)
    }

    fn handle_list_tools(&self) -> Result<Value, JsonRpcError> {
        let result = ListToolsResult {
            tools: get_tool_definitions(),
        };
        debug!("Listed {} tools", result.tools.len());
        to_result(result)
    }

    fn handle_call_tool(&self, params: Option<Value>) -> Result<Value, JsonRpcError> {
        let params: CallToolParams = match params {
            Some(p) => serde_json::from_value(p).map_err(|e| {
                JsonRpcError::invalid_params(&format!("Invalid tool params: {}", e))
            })?,
            None => return Err(JsonRpcError::invalid_params("Missing tool params")),
        };

        info!("Calling tool: {}", params.name);
        to_result(
            self.tool_handler
                .handle_tool_call(&params.name, params.arguments),
        )
    }

    fn lock_workbook(&self) -> Result<MutexGuard<'_, Workbook>, JsonRpcError> {
        self.workbook.lock().map_err(|_| {
            JsonRpcError::internal_error("workbook unavailable after an earlier failure")
        })
    }

    fn handle_list_resources(&self) -> Result<Value, JsonRpcError> {
        let workbook = self.lock_workbook()?;

        let mut resources = vec![ResourceDefinition {
            uri: "unicel://workbook".to_string(),
            name: "Workbook Metadata".to_string(),
            description: Some(
                "Current workbook metadata including sheets and settings".to_string(),
            ),
            mime_type: Some("application/json".to_string()),
        }];

        for sheet in (0..workbook.sheet_count()).filter_map(|i| workbook.get_sheet(i)) {
            resources.push(ResourceDefinition {
                uri: format!("unicel://sheet/{}", sheet.name()),
                name: format!("Sheet: {}", sheet.name()),
                description: Some(format!("Data from sheet '{}'", sheet.name())),
                mime_type: Some("application/json".to_string()),
            });
        }

        resources.push(ResourceDefinition {
            uri: "unicel://units/domains".to_string(),
            name: "Unit Domains".to_string(),
            description: Some("All available unit domains and units".to_string()),
            mime_type: Some("application/json".to_string()),
        });

        let result = ListResourcesResult { resources };
        debug!("Listed {} resources", result.resources.len());
        to_result(result)
    }

    fn handle_read_resource(&self, params: Option<Value>) -> Result<Value, JsonRpcError> {
        let params: ReadResourceParams = match params {
            Some(p) => serde_json::from_value(p).map_err(|e| {
                JsonRpcError::invalid_params(&format!("Invalid resource params: {}", e))
            })?,
            None => return Err(JsonRpcError::invalid_params("Missing resource params")),
        };

        info!("Reading resource: {}", params.uri);
        let data = self.resource_data(&params.uri)?;
        let text = serde_json::to_string_pretty(&data)
            .map_err(|e| JsonRpcError::internal_error(&e.to_string()))?;

        to_result(ReadResourceResult {
            contents: vec![ResourceContent {
                uri: params.uri,
                mime_type: Some("application/json".to_string()),
                text: Some(text),
            }],
        })
    }

    fn resource_data(&self, uri: &str) -> Result<Value, JsonRpcError> {
        if uri == "unicel://workbook" {
            Ok(serialize::workbook_metadata(&*self.lock_workbook()?))
        } else if let Some(sheet_name) = uri.strip_prefix("unicel://sheet/") {
            let workbook = self.lock_workbook()?;
            let sheet = workbook.get_sheet_by_name(sheet_name).ok_or_else(|| {
                JsonRpcError::invalid_params(&format!("Sheet not found: {}", sheet_name))
            })?;
            Ok(serialize::sheet_contents(sheet))
        } else if uri == "unicel://units/domains" {
            Ok(serialize::unit_catalog(&self.unit_library))
        } else {
            Err(JsonRpcError::invalid_params(&format!(
                "Unknown resource URI: {}",
                uri
            )))
        }
    }
}

fn to_result<T: serde::Serialize>(value: T) -> Result<Value, JsonRpcError> {
    serde_json::to_value(value).map_err(|e| JsonRpcError::internal_error(&e.to_string()))
}

fn error_response(id: Option<Value>, error: JsonRpcError) -> JsonRpcResponse {
    JsonRpcResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result: None,
        error: Some(error),
    }
}

/// Run the server over STDIN and STDOUT: on the workbook file at `path`
/// when one is given (see [`McpServer::open`]), else on a new empty
/// workbook that `save_workbook` can only save with an explicit path.
pub fn run_stdio(path: Option<&Path>) -> Result<(), String> {
    let library = UnitLibrary::new();
    let mut server = match path {
        Some(path) => McpServer::open(path, library)?,
        None => {
            info!("Starting with an empty workbook");
            McpServer::new(Workbook::new("Untitled"), library)
        }
    };
    server.run().map_err(|e| format!("Server error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_server_creation() {
        let workbook = Workbook::new("Test");
        let unit_library = UnitLibrary::new();
        let _server = McpServer::new(workbook, unit_library);
    }

    #[test]
    fn notifications_get_no_response() {
        let mut server = McpServer::new(Workbook::new("Test"), UnitLibrary::new());
        assert!(server
            .handle_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());
        assert!(server
            .handle_message(r#"{"jsonrpc":"2.0","method":"tools/list"}"#)
            .is_none());
    }

    #[test]
    fn requests_before_initialize_are_invalid() {
        let mut server = McpServer::new(Workbook::new("Test"), UnitLibrary::new());
        let response = server
            .handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
            .unwrap();
        assert_eq!(response.error.unwrap().code, -32600);
    }
}
