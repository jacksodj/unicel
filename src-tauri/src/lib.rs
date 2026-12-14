//! The Tauri shell: the desktop app (macOS, Windows, Linux) and the iOS
//! viewer around `unicel-app`.
//!
//! # What it is for
//!
//! Start the app ([`run`]), register one thin Tauri command per operation
//! (`commands.rs`), and adapt each platform (`platform/`). It holds no
//! application or engine logic: a command passes its arguments to
//! `unicel_app::AppState` (or, for the three that need the Tauri app
//! handle, to a function here) and returns the result.
//!
//! # What it must never depend on
//!
//! `unicel-core` or `unicel-mcp` directly: engine types reach it only
//! through `unicel-app`'s re-exports. `tests/workspace.rs` enforces it.
//!
//! The desktop app starts from `main.rs`. On iOS the app runs from this
//! library, which the Xcode project links as a static library (the
//! `mobile_entry_point` below); its name, `unicel_lib`, is what Tauri's
//! Xcode build step looks for.

mod app_builder;
mod bug_report;
mod commands;
mod log_capture;
mod platform;
mod resources;

pub use app_builder::run;

/// The mobile (iOS) entry point: the app runs from this library, which the
/// Xcode project links as a static library. The desktop app starts from
/// `main.rs`; both run [`run`].
#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn mobile_main() {
    run(tauri::generate_context!());
}
