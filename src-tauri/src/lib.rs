// Core library for Unicel unit-aware spreadsheet

pub mod app_builder;
pub mod commands;
pub mod core;
pub mod formats;
pub mod ios_support;
pub mod mcp;

// Re-export main types
pub use core::{
    cell::{Cell, CellValue},
    units::Unit,
    workbook::Workbook,
};

/// The mobile (iOS) entry point: the app runs from this library, which the
/// Xcode project links as a static library. The desktop app starts from
/// `main.rs`; both run [`app_builder::run`].
#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn mobile_main() {
    app_builder::run(tauri::generate_context!());
}
