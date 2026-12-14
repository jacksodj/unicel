// Internal MCP server exposing spreadsheet operations

mod mcp_server;

pub use mcp_server::{run_stdio, McpServer, PROTOCOL_VERSION};
