//! Application start-up, shared by the desktop binary (`main.rs`) and the
//! mobile entry point (`lib.rs`): logging, plugins, iOS set-up and every
//! Tauri command the frontend calls.

use serde::Serialize;
use tauri::{Manager, State};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::commands::{
    AppState, CellData, CommandError, ErrorKind, HistoryState, NamedRangeInfo, WorkbookInfo,
};
use crate::core::display::UnitGroup;
use crate::core::settings::UnitPreferences;
use crate::formats::json::LoadWarning;

/// How many recent log lines a bug report carries. Logs are captured on iOS
/// only.
#[cfg(target_os = "ios")]
const BUG_REPORT_LOG_LIMIT: usize = 300;
#[cfg(not(target_os = "ios"))]
const BUG_REPORT_LOG_LIMIT: usize = 0;

/// Start logging: `RUST_LOG`, or debug for this crate. On iOS the recent
/// lines are also kept for bug reports.
pub fn init_logging() {
    let subscriber = tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "unicel=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer());

    #[cfg(target_os = "ios")]
    let subscriber = subscriber.with(crate::ios_support::LogCaptureLayer);

    subscriber.init();
}

/// Run the application with the given context (`tauri::generate_context!()`
/// from the binary or the mobile entry point).
pub fn run(context: tauri::Context<tauri::Wry>) {
    init_logging();

    tracing::info!("Starting Unicel application");

    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    // The opener plugin sends bug reports to the mail app; only the mobile
    // UI uses it.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_opener::init());

    builder
        .manage(AppState::default())
        .setup(|app| {
            if let Err(err) = crate::ios_support::initialize_environment(app.handle()) {
                tracing::warn!("iOS environment setup failed: {err}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            create_workbook,
            get_workbook_info,
            get_sheet_cells,
            set_cell,
            save_workbook,
            load_workbook,
            get_load_warnings,
            get_current_file,
            get_recent_files,
            set_display_mode,
            get_display_mode,
            get_unit_preferences,
            update_unit_preferences,
            set_metric_system,
            set_currency_rate,
            get_currencies,
            list_units,
            get_units_in_use,
            get_base_units_in_use,
            get_cells_with_base_unit,
            export_debug_to_clipboard,
            export_to_excel,
            get_example_workbook_path,
            list_example_workbooks,
            set_active_sheet,
            add_sheet,
            rename_sheet,
            delete_sheet,
            sheet_has_data,
            list_named_ranges,
            create_named_range,
            rename_named_range,
            delete_named_range,
            get_named_range,
            get_named_range_for_cell,
            set_column_width,
            get_column_width,
            set_row_height,
            get_row_height,
            get_all_column_widths,
            get_all_row_heights,
            insert_column_before,
            insert_column_after,
            insert_row_before,
            insert_row_after,
            delete_column,
            delete_row,
            undo,
            redo,
            get_history_state,
            import_ios_pending_documents,
            prepare_bug_report,
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|_app, _event| {
            // A workbook opened with the app from another app or Files:
            // stage it and tell the frontend (`useFileOpening`).
            #[cfg(target_os = "ios")]
            if let tauri::RunEvent::Opened { urls } = _event {
                crate::ios_support::open_urls(_app, urls);
            }
        });
}

/// The bug report e-mail (`prepare_bug_report`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BugReportPayload {
    pub subject: String,
    pub body: String,
}

/// The platform named in bug reports.
fn platform_name() -> &'static str {
    if cfg!(target_os = "ios") {
        "iOS"
    } else {
        std::env::consts::OS
    }
}

/// Build a bug report from its parts.
pub fn bug_report(
    version: &str,
    app_name: &str,
    comment: &str,
    logs: &str,
    timestamp: &str,
) -> BugReportPayload {
    let platform = platform_name();
    let subject = format!("Unicel {platform} Bug Report v{version}");

    let comment = comment.trim();
    let comment = if comment.is_empty() {
        "(no comment provided)"
    } else {
        comment
    };
    let logs = if logs.is_empty() {
        "(no logs captured)"
    } else {
        logs
    };
    let body = format!(
        "User Comment:\n{comment}\n\n\
         App Info:\nVersion: {version}\nIdentifier: {app_name}\n\
         Platform: {platform}\nTimestamp: {timestamp}\n\n\
         Recent Logs:\n{logs}\n"
    );

    BugReportPayload { subject, body }
}

// The Tauri commands. Each is a thin wrapper over a function in
// `crate::commands` (or `crate::ios_support`).
//
// Commands that read or change cells, structure or sizes take an optional
// `sheet_index` (JS `sheetIndex`): the sheet to act on. Without it they act
// on the active sheet, as they always have; an index past the last sheet is
// a `sheet_not_found` error.
//
// Every command returns `Result<_, CommandError>`: a failure reaches the
// frontend as `{ "kind": "<snake_case kind>", "message": "<text>" }` (see
// `crate::commands::error`).

#[tauri::command]
fn create_workbook(state: State<AppState>, name: String) -> Result<(), CommandError> {
    crate::commands::create_workbook_impl(&state, name)
}

#[tauri::command]
fn get_workbook_info(state: State<AppState>) -> Result<WorkbookInfo, CommandError> {
    crate::commands::get_workbook_info_impl(&state)
}

#[tauri::command]
fn get_sheet_cells(
    state: State<AppState>,
    sheet_index: Option<usize>,
) -> Result<Vec<(String, CellData)>, CommandError> {
    crate::commands::get_sheet_cells_impl(&state, sheet_index)
}

/// Set a cell from typed text. A bare number typed over a number with a
/// unit keeps that unit unless `keep_unit` is `false`.
#[tauri::command]
fn set_cell(
    state: State<AppState>,
    address: String,
    value: String,
    sheet_index: Option<usize>,
    keep_unit: Option<bool>,
) -> Result<CellData, CommandError> {
    if keep_unit == Some(false) {
        crate::commands::set_cell_as_typed_impl(&state, sheet_index, address, value)
    } else {
        crate::commands::set_cell_impl(&state, sheet_index, address, value)
    }
}

#[tauri::command]
fn save_workbook(state: State<AppState>, path: String) -> Result<(), CommandError> {
    crate::commands::save_workbook_impl(&state, path)
}

#[tauri::command]
fn load_workbook(state: State<AppState>, path: String) -> Result<(), CommandError> {
    crate::commands::load_workbook_impl(&state, path)
}

#[tauri::command]
fn get_load_warnings(state: State<AppState>) -> Result<Vec<LoadWarning>, CommandError> {
    crate::commands::get_load_warnings_impl(&state)
}

#[tauri::command]
fn get_current_file(state: State<AppState>) -> Result<Option<String>, CommandError> {
    crate::commands::get_current_file_impl(&state)
}

#[tauri::command]
fn get_recent_files(state: State<AppState>) -> Result<Vec<String>, CommandError> {
    crate::commands::get_recent_files_impl(&state)
}

#[tauri::command]
fn set_display_mode(state: State<AppState>, mode: String) -> Result<(), CommandError> {
    crate::commands::set_display_mode_impl(&state, mode)
}

#[tauri::command]
fn get_display_mode(state: State<AppState>) -> Result<String, CommandError> {
    crate::commands::get_display_mode_impl(&state)
}

#[tauri::command]
fn get_unit_preferences(state: State<AppState>) -> Result<UnitPreferences, CommandError> {
    crate::commands::get_unit_preferences_impl(&state)
}

#[tauri::command]
fn update_unit_preferences(
    state: State<AppState>,
    preferences: UnitPreferences,
) -> Result<(), CommandError> {
    crate::commands::update_unit_preferences_impl(&state, preferences)
}

#[tauri::command]
fn set_metric_system(state: State<AppState>, system: String) -> Result<(), CommandError> {
    crate::commands::set_metric_system_impl(&state, system)
}

#[tauri::command]
fn set_currency_rate(
    state: State<AppState>,
    currency: String,
    rate: f64,
) -> Result<(), CommandError> {
    crate::commands::set_currency_rate_impl(&state, currency, rate)
}

#[tauri::command]
fn get_currencies(state: State<AppState>) -> Result<Vec<String>, CommandError> {
    crate::commands::get_currencies_impl(&state)
}

/// The library's units grouped by dimension, with labels, for the unit
/// preferences.
#[tauri::command]
fn list_units() -> Vec<UnitGroup> {
    crate::commands::list_units_impl()
}

#[tauri::command]
fn get_units_in_use(
    state: State<AppState>,
    sheet_index: Option<usize>,
) -> Result<Vec<String>, CommandError> {
    crate::commands::get_units_in_use_impl(&state, sheet_index)
}

#[tauri::command]
fn get_base_units_in_use(
    state: State<AppState>,
    sheet_index: Option<usize>,
) -> Result<Vec<String>, CommandError> {
    crate::commands::get_base_units_in_use_impl(&state, sheet_index)
}

#[tauri::command]
fn get_cells_with_base_unit(
    state: State<AppState>,
    base_unit: String,
    sheet_index: Option<usize>,
) -> Result<Vec<String>, CommandError> {
    crate::commands::get_cells_with_base_unit_impl(&state, sheet_index, &base_unit)
}

#[tauri::command]
fn export_debug_to_clipboard(
    state: State<AppState>,
    frontend_version: Option<String>,
    frontend_commit: Option<String>,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::export_debug_to_clipboard_impl(
        &state,
        sheet_index,
        frontend_version,
        frontend_commit,
    )
}

#[tauri::command]
fn export_to_excel(state: State<AppState>, path: String) -> Result<(), CommandError> {
    crate::commands::export_to_excel_impl(&state, path)
}

#[tauri::command]
fn get_example_workbook_path(
    app: tauri::AppHandle,
    filename: String,
) -> Result<String, CommandError> {
    // Only a bare file name inside the examples folder may be asked for.
    crate::commands::validate_example_filename(&filename)?;

    // On iOS: the copy seeded into the app's folder, else the bundled file.
    if let Some(path) = crate::ios_support::example_workbook_path(&app, &filename)? {
        return Ok(path.to_string_lossy().to_string());
    }

    // Try to resolve as a bundled resource first (works in production)
    let resource_path = format!("examples/{}", filename);
    if let Ok(path) = app
        .path()
        .resolve(&resource_path, tauri::path::BaseDirectory::Resource)
    {
        if path.exists() {
            return Ok(path.to_string_lossy().to_string());
        }
    }

    // Fallback for development builds only: look in src-tauri/examples/.
    // Release builds must not carry the build machine's source path.
    #[cfg(debug_assertions)]
    {
        let dev_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(&filename);

        if dev_path.exists() {
            return Ok(dev_path.to_string_lossy().to_string());
        }
    }

    Err(CommandError::new(
        ErrorKind::Io,
        format!("Example file not found: {}", filename),
    ))
}

#[tauri::command]
fn list_example_workbooks() -> Vec<(String, String)> {
    crate::commands::example_workbooks()
}

#[tauri::command]
fn set_active_sheet(state: State<AppState>, index: usize) -> Result<(), CommandError> {
    crate::commands::set_active_sheet_impl(&state, index)
}

#[tauri::command]
fn add_sheet(state: State<AppState>) -> Result<usize, CommandError> {
    crate::commands::add_sheet_impl(&state)
}

#[tauri::command]
fn rename_sheet(
    state: State<AppState>,
    index: usize,
    new_name: String,
) -> Result<(), CommandError> {
    crate::commands::rename_sheet_impl(&state, index, new_name)
}

#[tauri::command]
fn delete_sheet(state: State<AppState>, index: usize) -> Result<(), CommandError> {
    crate::commands::delete_sheet_impl(&state, index)
}

#[tauri::command]
fn sheet_has_data(state: State<AppState>, index: usize) -> Result<bool, CommandError> {
    crate::commands::sheet_has_data_impl(&state, index)
}

#[tauri::command]
fn list_named_ranges(state: State<AppState>) -> Result<Vec<NamedRangeInfo>, CommandError> {
    crate::commands::list_named_ranges_impl(&state)
}

#[tauri::command]
fn create_named_range(
    state: State<AppState>,
    name: String,
    sheet_index: usize,
    cell_address: String,
) -> Result<(), CommandError> {
    crate::commands::create_named_range_impl(&state, name, sheet_index, cell_address)
}

#[tauri::command]
fn rename_named_range(
    state: State<AppState>,
    old_name: String,
    new_name: String,
) -> Result<(), CommandError> {
    crate::commands::rename_named_range_impl(&state, old_name, new_name)
}

#[tauri::command]
fn delete_named_range(state: State<AppState>, name: String) -> Result<(), CommandError> {
    crate::commands::delete_named_range_impl(&state, name)
}

#[tauri::command]
fn get_named_range(state: State<AppState>, name: String) -> Result<NamedRangeInfo, CommandError> {
    crate::commands::get_named_range_impl(&state, name)
}

#[tauri::command]
fn get_named_range_for_cell(
    state: State<AppState>,
    sheet_index: usize,
    cell_address: String,
) -> Result<Option<String>, CommandError> {
    crate::commands::get_named_range_for_cell_impl(&state, sheet_index, cell_address)
}

#[tauri::command]
fn set_column_width(
    state: State<AppState>,
    col: String,
    width: f64,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::set_column_width_impl(&state, sheet_index, col, width)
}

#[tauri::command]
fn get_column_width(
    state: State<AppState>,
    col: String,
    sheet_index: Option<usize>,
) -> Result<Option<f64>, CommandError> {
    crate::commands::get_column_width_impl(&state, sheet_index, col)
}

#[tauri::command]
fn set_row_height(
    state: State<AppState>,
    row: usize,
    height: f64,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::set_row_height_impl(&state, sheet_index, row, height)
}

#[tauri::command]
fn get_row_height(
    state: State<AppState>,
    row: usize,
    sheet_index: Option<usize>,
) -> Result<Option<f64>, CommandError> {
    crate::commands::get_row_height_impl(&state, sheet_index, row)
}

#[tauri::command]
fn get_all_column_widths(
    state: State<AppState>,
    sheet_index: Option<usize>,
) -> Result<std::collections::HashMap<String, f64>, CommandError> {
    crate::commands::get_all_column_widths_impl(&state, sheet_index)
}

#[tauri::command]
fn get_all_row_heights(
    state: State<AppState>,
    sheet_index: Option<usize>,
) -> Result<std::collections::HashMap<usize, f64>, CommandError> {
    crate::commands::get_all_row_heights_impl(&state, sheet_index)
}

#[tauri::command]
fn insert_column_before(
    state: State<AppState>,
    col: String,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::insert_column_before_impl(&state, sheet_index, col)
}

#[tauri::command]
fn insert_column_after(
    state: State<AppState>,
    col: String,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::insert_column_after_impl(&state, sheet_index, col)
}

#[tauri::command]
fn insert_row_before(
    state: State<AppState>,
    row: usize,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::insert_row_before_impl(&state, sheet_index, row)
}

#[tauri::command]
fn insert_row_after(
    state: State<AppState>,
    row: usize,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::insert_row_after_impl(&state, sheet_index, row)
}

#[tauri::command]
fn delete_column(
    state: State<AppState>,
    col: String,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::delete_column_impl(&state, sheet_index, col)
}

#[tauri::command]
fn delete_row(
    state: State<AppState>,
    row: usize,
    sheet_index: Option<usize>,
) -> Result<(), CommandError> {
    crate::commands::delete_row_impl(&state, sheet_index, row)
}

/// Undo the latest change; returns its label ("Edit B3"). Fails with
/// `invalid_input` "Nothing to undo" when there is none.
#[tauri::command]
fn undo(state: State<AppState>) -> Result<String, CommandError> {
    crate::commands::undo_impl(&state)
}

/// Redo the latest undone change; returns its label. Fails with
/// `invalid_input` "Nothing to redo" when there is none.
#[tauri::command]
fn redo(state: State<AppState>) -> Result<String, CommandError> {
    crate::commands::redo_impl(&state)
}

/// Whether Undo and Redo can run, and the labels of what they would do.
#[tauri::command]
fn get_history_state(state: State<AppState>) -> Result<HistoryState, CommandError> {
    crate::commands::get_history_state_impl(&state)
}

/// On iOS, import the workbooks other apps have shared with this one and
/// return their paths in the app's folder (empty elsewhere).
#[tauri::command]
fn import_ios_pending_documents() -> Result<Vec<String>, CommandError> {
    crate::ios_support::import_pending_documents()
}

/// The subject and body of a bug report e-mail: the user's comment, the
/// app's version and platform, and (on iOS) the recent log lines.
#[tauri::command]
fn prepare_bug_report(
    app: tauri::AppHandle,
    comment: String,
) -> Result<BugReportPayload, CommandError> {
    let package = app.package_info();
    Ok(bug_report(
        &package.version.to_string(),
        &package.name,
        &comment,
        &crate::ios_support::collect_recent_logs(BUG_REPORT_LOG_LIMIT),
        &chrono::Utc::now().to_rfc3339(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bug_report_carries_comment_version_and_logs() {
        let report = bug_report("0.6.0", "unicel", "  It crashed  ", "line 1\nline 2", "T");
        assert!(
            report.subject.ends_with("Bug Report v0.6.0"),
            "{}",
            report.subject
        );
        assert!(
            report
                .body
                .starts_with("User Comment:\nIt crashed\n\nApp Info:\n"),
            "{}",
            report.body
        );
        assert!(report
            .body
            .contains("Version: 0.6.0\nIdentifier: unicel\nPlatform: "));
        assert!(report.body.contains("Timestamp: T\n"));
        assert!(report.body.ends_with("Recent Logs:\nline 1\nline 2\n"));
    }

    #[test]
    fn bug_report_without_comment_or_logs_says_so() {
        let report = bug_report("0.6.0", "unicel", "   ", "", "T");
        assert!(report.body.contains("(no comment provided)"));
        assert!(report.body.contains("Recent Logs:\n(no logs captured)\n"));
    }
}
