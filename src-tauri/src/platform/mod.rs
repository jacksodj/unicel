//! The platform seam: everything the app does differently on one platform,
//! behind one trait, [`Platform`], with one implementation per platform
//! module. The builder (`app_builder.rs`) and the commands call
//! [`Current`], so they hold no `cfg(target_os)` branches of their own.
//!
//! | Module | Platforms | What it does |
//! | --- | --- | --- |
//! | `desktop.rs` | macOS, Windows, Linux | Nothing extra: paths are opened as given, examples come from the bundled resources, Excel exports go through a save dialog, logs are not captured. |
//! | `ios.rs` | iOS | Imports workbooks into the app's sandbox, seeds the examples into `Documents/Unicel`, exports Excel files into `Documents/Unicel/Exports`, opens files sent from other apps, keeps recent log lines for bug reports. |
//!
//! `ios.rs`'s file handling is plain Rust over explicit directories and is
//! compiled and tested on every platform; only its [`Platform`]
//! implementation, which finds the iOS folders, is iOS-only.
//!
//! # Adding a platform (Android)
//!
//! 1. Add `android.rs` with a unit struct that implements [`Platform`].
//! 2. Declare it below with `#[cfg(target_os = "android")] mod android;`
//!    and select it with
//!    `#[cfg(target_os = "android")] pub(crate) type Current = android::Android;`.
//!
//! Until then an Android build stops here with "cannot find type `Current`",
//! which is the point: nothing else in the workspace changes, because
//! `unicel-app` and `unicel-core` know no platform. Capabilities
//! (`capabilities/mobile.json` already covers every mobile platform) and
//! `gen/android` (from `tauri android init`) are the other Android pieces.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Builder, RunEvent, Wry};
use unicel_app::CommandError;

#[cfg(desktop)]
mod desktop;
// Compiled on every platform so that CI tests its file handling; only iOS
// selects it.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
mod ios;

/// The platform this build runs on.
#[cfg(desktop)]
pub(crate) type Current = desktop::Desktop;
/// The platform this build runs on.
#[cfg(target_os = "ios")]
pub(crate) type Current = ios::Ios;

/// What a platform supplies. Every item is called from exactly one place:
/// the builder, a command, or [`unicel_app::AppState`]'s path hook.
pub(crate) trait Platform {
    /// The platform's name in bug reports.
    const NAME: &'static str;

    /// What the frontend is told it runs on, before its first script runs
    /// (`window.__UNICEL_PLATFORM__`, see `app_builder::platform_script`):
    /// `"ios"`, `"android"` or `"desktop"`. The frontend shows the mobile
    /// viewer for `"ios"` and the desktop UI for `"desktop"`.
    const WEBVIEW_PLATFORM: &'static str;

    /// How many recent log lines a bug report carries. Zero means logs are
    /// not captured at all (`app_builder::init_logging` installs the
    /// capture layer only when this is above zero).
    const BUG_REPORT_LOG_LINES: usize;

    /// Add the plugins only this platform uses to the builder.
    fn plugins(builder: Builder<Wry>) -> Builder<Wry>;

    /// Set up at start-up (folders, bundled files), before any command
    /// runs. A failure is logged and the app starts anyway.
    fn initialize(app: &AppHandle) -> Result<(), CommandError>;

    /// The path to open for a workbook the user chose at `path`
    /// (installed as [`unicel_app::AppState`]'s path preparer).
    fn prepare_workbook_path(path: &Path) -> Result<PathBuf, CommandError>;

    /// Import the workbooks other apps have shared with this one and
    /// return their paths (`import_ios_pending_documents`).
    fn import_pending_documents() -> Result<Vec<String>, CommandError>;

    /// The folder `export_to_excel_folder` writes Excel files into, or
    /// `None` where the user picks a file in a save dialog instead
    /// (installed as [`unicel_app::AppState`]'s export folder).
    fn export_folder() -> Result<Option<PathBuf>, CommandError>;

    /// This platform's own copy of an example workbook, if it keeps one;
    /// `None` falls back to the bundled resource
    /// (`get_example_workbook_path`).
    fn example_workbook_path(
        app: &AppHandle,
        filename: &str,
    ) -> Result<Option<PathBuf>, CommandError>;

    /// Handle an application event (a file opened with the app, ...).
    fn on_run_event(app: &AppHandle, event: RunEvent);
}
