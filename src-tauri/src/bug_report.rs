//! `prepare_bug_report`: the bug report e-mail, from the app's package
//! information, the platform's name and its captured log lines.

use crate::log_capture::collect_recent_logs;
use crate::platform::{Current, Platform};
use unicel_app::{BugReportPayload, CommandError};

/// Where "Report a Problem" (the iOS viewer) sends its e-mail. This is the
/// project owner's own address for now; change it here (and only here) to
/// move bug reports to a project or support address.
pub(crate) const BUG_REPORT_ADDRESS: &str = "jacksodj@yahoo.com";

/// The recipient, subject and body of a bug report e-mail: the user's comment, the
/// app's version and platform, and (where the platform captures them) the
/// recent log lines.
pub(crate) fn prepare(
    app: tauri::AppHandle,
    comment: String,
) -> Result<BugReportPayload, CommandError> {
    let package = app.package_info();
    Ok(unicel_app::bug_report(
        BUG_REPORT_ADDRESS,
        &package.version.to_string(),
        &package.name,
        Current::NAME,
        &comment,
        &collect_recent_logs(Current::BUG_REPORT_LOG_LINES),
        &chrono::Utc::now().to_rfc3339(),
    ))
}
