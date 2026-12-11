// MCP (Model Context Protocol) integration

pub mod args;
pub mod document;
pub mod serialize;
pub mod server;
pub mod tools;
pub mod types;

pub use server::{run_stdio, McpServer};
pub use tools::{get_tool_definitions, ToolHandler};
pub use types::*;
