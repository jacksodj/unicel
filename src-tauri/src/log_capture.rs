//! The recent log lines a bug report carries: a tracing layer that keeps
//! the last [`LOG_CAPACITY`] lines in memory. Platform-neutral; whether it
//! is installed is the platform's choice (`platform::Platform`).

use std::collections::VecDeque;
use std::fmt;
use std::sync::{LazyLock, Mutex};
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

/// How many log lines are kept.
pub const LOG_CAPACITY: usize = 500;

static LOG_BUFFER: LazyLock<Mutex<VecDeque<String>>> =
    LazyLock::new(|| Mutex::new(VecDeque::with_capacity(LOG_CAPACITY)));

fn push_log_line(line: String) {
    // A poisoned buffer only loses log lines.
    if let Ok(mut buffer) = LOG_BUFFER.lock() {
        if buffer.len() == LOG_CAPACITY {
            buffer.pop_front();
        }
        buffer.push_back(line);
    }
}

/// The last `limit` captured log lines, oldest first, one per line.
pub fn collect_recent_logs(limit: usize) -> String {
    let Ok(buffer) = LOG_BUFFER.lock() else {
        return String::new();
    };
    let skip = buffer.len().saturating_sub(limit);
    buffer
        .iter()
        .skip(skip)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Default)]
struct EventFieldCollector {
    message: Option<String>,
    fields: Vec<String>,
}

impl Visit for EventFieldCollector {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" && self.message.is_none() {
            self.message = Some(value.to_string());
        } else {
            self.fields.push(format!("{}=\"{value}\"", field.name()));
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" && self.message.is_none() {
            self.message = Some(format!("{value:?}"));
        } else {
            self.fields.push(format!("{}={value:?}", field.name()));
        }
    }
}

fn format_event<S>(event: &Event<'_>, ctx: &Context<'_, S>) -> Option<String>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    let metadata = event.metadata();
    let mut collector = EventFieldCollector::default();
    event.record(&mut collector);

    let mut line = format!("{} {}:", metadata.level(), metadata.target());
    if let Some(scope) = ctx.event_scope(event) {
        let spans: Vec<_> = scope.from_root().map(|span| span.name()).collect();
        if !spans.is_empty() {
            line.push(' ');
            line.push_str(&spans.join("::"));
        }
    }
    if let Some(message) = &collector.message {
        line.push(' ');
        line.push_str(message);
    }
    if !collector.fields.is_empty() {
        line.push(' ');
        line.push_str(&collector.fields.join(" "));
    }

    let line = line.trim_end().to_string();
    (!line.is_empty()).then_some(line)
}

/// A tracing layer that keeps the last [`LOG_CAPACITY`] log lines in memory
/// for [`collect_recent_logs`]. Installed only on a platform whose bug
/// reports carry log lines (`Platform::BUG_REPORT_LOG_LINES` above zero;
/// see `app_builder::init_logging`).
#[derive(Default)]
pub struct LogCaptureLayer;

impl<S> Layer<S> for LogCaptureLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        if let Some(line) = format_event(event, &ctx) {
            push_log_line(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_logs_keep_the_latest_lines() {
        use tracing_subscriber::layer::SubscriberExt;

        let subscriber = tracing_subscriber::registry().with(LogCaptureLayer);
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("load");
            let _guard = span.enter();
            tracing::warn!(cells = 3, "capture-test {}", "first");
            tracing::info!(file = "x.usheet", "capture-test second");
        });
        let logs = collect_recent_logs(LOG_CAPACITY);
        let ours: Vec<&str> = logs
            .lines()
            .filter(|l| l.contains("capture-test"))
            .collect();
        assert_eq!(ours.len(), 2, "{logs}");
        assert!(ours[0].starts_with("WARN "), "{}", ours[0]);
        assert!(
            ours[0].contains(" load capture-test first cells=3"),
            "{}",
            ours[0]
        );
        assert!(
            ours[1].contains("capture-test second file=\"x.usheet\""),
            "{}",
            ours[1]
        );

        // The limit keeps the newest lines.
        let last = collect_recent_logs(1);
        assert_eq!(last.lines().count(), 1);
    }
}
