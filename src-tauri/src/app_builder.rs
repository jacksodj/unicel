//! Application start-up, shared by the desktop binary (`main.rs`) and the
//! mobile entry point (`lib.rs`): logging, plugins, the application state,
//! platform set-up and the command handler. Everything that differs by
//! platform comes from [`Current`] (see `platform/mod.rs`).

use crate::platform::{Current, Platform};
use crate::{commands, log_capture::LogCaptureLayer};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use unicel_app::AppState;

/// Start logging: `RUST_LOG`, or debug for Unicel's crates. Where the
/// platform's bug reports carry log lines, the recent lines are also kept
/// in memory.
fn init_logging() {
    let capture = (Current::BUG_REPORT_LOG_LINES != 0).then_some(LogCaptureLayer);
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "unicel=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .with(capture)
        .init();
}

/// Run the application with the given context (`tauri::generate_context!()`
/// from the binary or the mobile entry point).
pub fn run(context: tauri::Context<tauri::Wry>) {
    init_logging();

    tracing::info!("Starting Unicel application");

    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    Current::plugins(builder)
        .manage(AppState::with_path_preparer(Current::prepare_workbook_path))
        .setup(|app| {
            if let Err(err) = Current::initialize(app.handle()) {
                tracing::warn!("Platform setup failed: {err}");
            }
            Ok(())
        })
        .invoke_handler(commands::handler())
        .build(context)
        .expect("error while building tauri application")
        .run(Current::on_run_event);
}
