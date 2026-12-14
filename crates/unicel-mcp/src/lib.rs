//! Unicel's Model Context Protocol server: an open workbook exposed to AI
//! clients as tools (read and write cells, convert units, save), spoken as
//! JSON-RPC over standard input and output.
//!
//! # What it promises
//!
//! - **The engine's answers.** Every value it reports is computed by
//!   `unicel-core`, the same engine the app uses; a write recalculates
//!   before it returns, and a save goes through the `.usheet` format.
//! - **A stable wire format** (`docs/MCP_SERVER.md`): the tool names and
//!   argument and result shapes in [`get_tool_definitions`] and
//!   [`ToolHandler`], and the protocol types re-exported from `types`.
//!
//! The `unicel-mcp-server` binary (`src/main.rs`) runs [`run_stdio`].
//!
//! # What it must never depend on
//!
//! Tauri, the app's application layer (`unicel-app`) or the shell. It
//! depends on `unicel-core` only; `src-tauri/tests/workspace.rs` fails if
//! that changes.

mod args;
mod document;
mod serialize;
mod server;
mod tools;
mod types;

pub use server::{run_stdio, McpServer, PROTOCOL_VERSION};
pub use tools::{get_tool_definitions, ToolHandler};
pub use types::*;
