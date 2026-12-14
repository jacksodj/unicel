//! The `unicel-mcp-server` binary: a Unicel workbook served over the Model
//! Context Protocol (JSON-RPC over standard input and output).
//!
//! All the logic lives in the library (`unicel_mcp`), where it is compiled
//! and tested; this file only sets up logging and reads the command line.
//!
//! Usage:
//!
//! ```text
//! unicel-mcp-server [workbook_file]
//! ```
//!
//! With a file, the server serves that workbook (creating it on the first
//! save_workbook if it does not exist yet). Without one, it starts with an
//! empty workbook. Requests are read from stdin, responses written to
//! stdout, logs to stderr.

use std::path::PathBuf;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr) // stdout carries the JSON-RPC messages
        .init();

    let path = std::env::args_os().nth(1).map(PathBuf::from);
    if let Err(e) = unicel_mcp::run_stdio(path.as_deref()) {
        tracing::error!("{}", e);
        std::process::exit(1);
    }
}
