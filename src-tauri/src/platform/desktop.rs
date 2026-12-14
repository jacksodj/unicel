//! The desktop platforms (macOS, Windows, Linux): one shell, nothing
//! platform-specific to do. Files open where they are, examples come from
//! the bundled resources and logs go to the terminal only.

use super::Platform;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Builder, RunEvent, Wry};
use unicel_app::CommandError;

pub(crate) struct Desktop;

impl Platform for Desktop {
    const NAME: &'static str = std::env::consts::OS;

    const WEBVIEW_PLATFORM: &'static str = "desktop";

    const BUG_REPORT_LOG_LINES: usize = 0;

    fn plugins(builder: Builder<Wry>) -> Builder<Wry> {
        builder
    }

    fn initialize(_app: &AppHandle) -> Result<(), CommandError> {
        Ok(())
    }

    fn prepare_workbook_path(path: &Path) -> Result<PathBuf, CommandError> {
        Ok(path.to_path_buf())
    }

    fn import_pending_documents() -> Result<Vec<String>, CommandError> {
        Ok(Vec::new())
    }

    /// The desktop exports through a save dialog (`export_to_excel`).
    fn export_folder() -> Result<Option<PathBuf>, CommandError> {
        Ok(None)
    }

    fn example_workbook_path(
        _app: &AppHandle,
        _filename: &str,
    ) -> Result<Option<PathBuf>, CommandError> {
        Ok(None)
    }

    fn on_run_event(_app: &AppHandle, _event: RunEvent) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_points_change_nothing() {
        let path = Path::new("/some/where/book.usheet");
        assert_eq!(Desktop::prepare_workbook_path(path).unwrap(), path);
        assert!(Desktop::import_pending_documents().unwrap().is_empty());
        assert_eq!(Desktop::export_folder().unwrap(), None);
        assert_eq!(Desktop::WEBVIEW_PLATFORM, "desktop");
    }
}
