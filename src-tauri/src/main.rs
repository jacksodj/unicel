// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// The desktop app. Start-up and the Tauri commands live in
// `unicel_lib::app_builder`, which the mobile entry point (`lib.rs`) shares.
fn main() {
    unicel_lib::app_builder::run(tauri::generate_context!());
}
