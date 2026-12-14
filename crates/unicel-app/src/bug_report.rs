//! The bug report e-mail: the user's comment, the app's version and
//! platform, and the recent log lines, as a subject and a body, and the
//! address the shell sends it to.

use crate::dto::BugReportPayload;

/// Build a bug report from its parts. `platform` is the name the shell
/// gives its platform ("iOS", "macos", "windows", ...); `logs` the recent
/// log lines, if the shell captures any; `recipient` the address the shell
/// sends reports to.
pub fn bug_report(
    recipient: &str,
    version: &str,
    app_name: &str,
    platform: &str,
    comment: &str,
    logs: &str,
    timestamp: &str,
) -> BugReportPayload {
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

    BugReportPayload {
        recipient: recipient.to_string(),
        subject,
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bug_report_carries_comment_version_and_logs() {
        let report = bug_report(
            "bugs@example.com",
            "0.6.0",
            "unicel",
            "linux",
            "  It crashed  ",
            "line 1\nline 2",
            "T",
        );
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
        assert_eq!(report.recipient, "bugs@example.com");
    }

    #[test]
    fn bug_report_without_comment_or_logs_says_so() {
        let report = bug_report("b@example.com", "0.6.0", "unicel", "linux", "   ", "", "T");
        assert!(report.body.contains("(no comment provided)"));
        assert!(report.body.contains("Recent Logs:\n(no logs captured)\n"));
    }
}
