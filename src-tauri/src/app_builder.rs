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

/// The script that tells the frontend which platform it runs on, before
/// any of its own scripts: `window.__UNICEL_PLATFORM__ = "ios";`. The
/// frontend (`src/hooks/useMobile.ts`) reads it to choose the mobile
/// viewer or the desktop UI on its first render; the user agent alone
/// cannot tell an iPad (which reports itself as a Mac) from a Mac.
/// The names are plain lowercase ASCII, which Rust's `{:?}` quotes exactly
/// as JavaScript would.
fn platform_script(platform: &str) -> String {
    debug_assert!(platform.chars().all(|c| c.is_ascii_lowercase()));
    format!("window.__UNICEL_PLATFORM__ = {platform:?};")
}

/// A plugin with no commands that runs [`platform_script`] in every page.
fn platform_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("unicel-platform")
        .js_init_script(platform_script(Current::WEBVIEW_PLATFORM))
        .build()
}

/// Run the application with the given context (`tauri::generate_context!()`
/// from the binary or the mobile entry point).
pub fn run(context: tauri::Context<tauri::Wry>) {
    init_logging();

    tracing::info!("Starting Unicel application");

    let builder = tauri::Builder::default()
        .plugin(platform_plugin())
        .plugin(tauri_plugin_dialog::init());
    Current::plugins(builder)
        .manage(
            AppState::with_path_preparer(Current::prepare_workbook_path)
                .with_export_folder(Current::export_folder),
        )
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

#[cfg(test)]
mod tests {
    use super::platform_script;

    #[test]
    fn the_platform_script_sets_a_quoted_name() {
        assert_eq!(
            platform_script("ios"),
            r#"window.__UNICEL_PLATFORM__ = "ios";"#
        );
        assert_eq!(
            platform_script("desktop"),
            r#"window.__UNICEL_PLATFORM__ = "desktop";"#
        );
    }
}
