//! iOS support: where workbooks live in the app's sandbox, importing files
//! shared from other apps, seeding the example workbooks, and the recent log
//! lines a bug report carries.
//!
//! On iOS the app may only keep files inside its own container. A workbook
//! opened from elsewhere (shared from Mail or Messages, picked in Files, or
//! bundled with the app) is copied into `Documents/Unicel/Imports` and the
//! copy is opened. When iCloud Drive is available, copies are mirrored into
//! the app's iCloud container as well.
//!
//! The file logic works on explicit directories and is compiled and tested
//! on every platform; only finding the iOS directories and the bundled
//! resources is iOS-specific. On other platforms the public entry points do
//! nothing: [`prepare_workbook_path`] returns the path unchanged and
//! [`import_pending_documents`] finds nothing.

use crate::commands::{CommandError, ErrorKind};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

/// The app's folder inside each storage root (`Documents/Unicel`).
pub const APP_FOLDER_NAME: &str = "Unicel";
/// Where imported workbooks are copied, inside the app folder.
pub const IMPORT_FOLDER_NAME: &str = "Imports";
/// Where the example workbooks are seeded, inside the app folder.
pub const EXAMPLES_FOLDER_NAME: &str = "Examples";
/// The iCloud container named in the app's entitlements.
pub const ICLOUD_CONTAINER_ID: &str = "iCloud.com.unicel.app";

fn io_error(message: String) -> CommandError {
    CommandError::new(ErrorKind::Io, message)
}

/// Whether `path` names a `.usheet` file (extension in any case).
pub fn is_usheet(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("usheet"))
}

/// The folder name iOS gives an iCloud container under
/// `~/Library/Mobile Documents`: the identifier with `.` replaced by `~`.
pub fn icloud_container_folder(id: &str) -> String {
    id.replace('.', "~")
}

/// A path in `dir` for `filename` that does not exist yet: the name itself,
/// or `stem (1).ext`, `stem (2).ext`, ...
pub fn unique_destination(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }

    let name = Path::new(filename);
    let stem = name
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("Workbook");
    let ext = name.extension().and_then(OsStr::to_str).unwrap_or_default();

    (1..)
        .map(|counter| {
            if ext.is_empty() {
                dir.join(format!("{stem} ({counter})"))
            } else {
                dir.join(format!("{stem} ({counter}).{ext}"))
            }
        })
        .find(|candidate| !candidate.exists())
        .expect("an unused file name exists")
}

fn ensure_dir(path: &Path) -> Result<(), CommandError> {
    fs::create_dir_all(path).map_err(|e| {
        io_error(format!(
            "Failed to create directory {}: {e}",
            path.display()
        ))
    })
}

/// Create the app's folders (`Imports`, `Examples`) in each storage root.
pub fn create_app_folders(roots: &[PathBuf]) -> Result<(), CommandError> {
    for root in roots {
        ensure_dir(&root.join(IMPORT_FOLDER_NAME))?;
        ensure_dir(&root.join(EXAMPLES_FOLDER_NAME))?;
    }
    Ok(())
}

/// Copy the example workbooks into each root's `Examples` folder, leaving
/// any copy that is already there. `examples` pairs each file name with the
/// bundled file to copy.
pub fn seed_examples(examples: &[(String, PathBuf)], roots: &[PathBuf]) {
    for (filename, source) in examples {
        for root in roots {
            let dest = root.join(EXAMPLES_FOLDER_NAME).join(filename);
            if dest.exists() {
                continue;
            }
            tracing::info!("Seeding example {} into {}", filename, dest.display());
            if let Err(err) = fs::copy(source, &dest) {
                tracing::warn!(
                    "Failed to copy example {} -> {}: {err}",
                    source.display(),
                    dest.display()
                );
            }
        }
    }
}

/// The seeded copy of an example workbook in the first root that has one.
pub fn find_example(roots: &[PathBuf], filename: &str) -> Option<PathBuf> {
    roots
        .iter()
        .map(|root| root.join(EXAMPLES_FOLDER_NAME).join(filename))
        .find(|candidate| candidate.exists())
}

/// Copy `source` into the first root's `Imports` folder under a name not yet
/// used, mirror it into the other roots, and return the first copy.
pub fn copy_into_imports(source: &Path, roots: &[PathBuf]) -> Result<PathBuf, CommandError> {
    let filename = source.file_name().and_then(OsStr::to_str).ok_or_else(|| {
        CommandError::invalid_input(format!("Invalid file name: {}", source.display()))
    })?;
    let (primary, mirrors) = roots
        .split_first()
        .ok_or_else(|| CommandError::internal("No storage folder for imported workbooks"))?;

    let imports = primary.join(IMPORT_FOLDER_NAME);
    ensure_dir(&imports)?;
    let destination = unique_destination(&imports, filename);
    tracing::info!(
        "Copying workbook into the app's folder: {} -> {}",
        source.display(),
        destination.display()
    );
    fs::copy(source, &destination).map_err(|e| {
        io_error(format!(
            "Failed to copy workbook {} -> {}: {e}",
            source.display(),
            destination.display()
        ))
    })?;

    for root in mirrors {
        let mirror_dir = root.join(IMPORT_FOLDER_NAME);
        if ensure_dir(&mirror_dir).is_ok() {
            let mirror = unique_destination(&mirror_dir, filename);
            if let Err(err) = fs::copy(&destination, &mirror) {
                tracing::warn!("Failed to mirror workbook into {}: {err}", mirror.display());
            }
        }
    }

    Ok(destination)
}

/// Whether `path` is inside `dir`, as written or once both are resolved
/// (iOS reports the same folder as `/var/...` and `/private/var/...`).
fn is_inside(path: &Path, dir: &Path) -> bool {
    path.starts_with(dir)
        || matches!(
            (path.canonicalize(), dir.canonicalize()),
            (Ok(path), Ok(dir)) if path.starts_with(&dir)
        )
}

/// The path to open for `path`: `path` itself when it is already inside
/// `app_dir`, otherwise a copy made by [`copy_into_imports`]. A source in a
/// system `Inbox` folder (where iOS puts files shared with the app) is
/// removed once copied.
pub fn stage_workbook(
    path: &Path,
    app_dir: &Path,
    roots: &[PathBuf],
) -> Result<PathBuf, CommandError> {
    if !is_usheet(path) {
        return Err(CommandError::invalid_input(format!(
            "File is not a .usheet workbook: {}",
            path.display()
        )));
    }
    if is_inside(path, app_dir) {
        return Ok(path.to_path_buf());
    }

    let destination = copy_into_imports(path, roots)?;

    let in_inbox = path
        .parent()
        .and_then(Path::file_name)
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.eq_ignore_ascii_case("Inbox"));
    if in_inbox {
        tracing::info!("Removing source Inbox file: {}", path.display());
        if let Err(err) = fs::remove_file(path) {
            tracing::warn!("Failed to remove inbox file {}: {err}", path.display());
        }
    }

    Ok(destination.canonicalize().unwrap_or(destination))
}

/// Stage every `.usheet` file waiting in the given `Inbox` folders and
/// return the staged paths. A file that cannot be staged is logged and
/// skipped; a folder that does not exist is skipped.
pub fn import_inboxes(
    inboxes: &[PathBuf],
    app_dir: &Path,
    roots: &[PathBuf],
) -> Result<Vec<String>, CommandError> {
    let mut imported = Vec::new();
    for inbox in inboxes {
        if !inbox.exists() {
            continue;
        }
        let entries = fs::read_dir(inbox).map_err(|e| {
            io_error(format!(
                "Failed to read Inbox folder {}: {e}",
                inbox.display()
            ))
        })?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| is_usheet(path))
            .collect();
        paths.sort();
        for path in paths {
            match stage_workbook(&path, app_dir, roots) {
                Ok(dest) => {
                    tracing::info!("Imported shared workbook: {}", dest.display());
                    imported.push(dest.to_string_lossy().into_owned());
                }
                Err(err) => {
                    tracing::warn!("Failed to import shared workbook {}: {err}", path.display());
                }
            }
        }
    }
    Ok(imported)
}

// ---------------------------------------------------------------------------
// Recent log lines, for bug reports
// ---------------------------------------------------------------------------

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
/// for [`collect_recent_logs`]. Installed on iOS only (see
/// `app_builder::init_logging`), where a bug report carries them.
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

// ---------------------------------------------------------------------------
// The iOS directories and bundled resources
// ---------------------------------------------------------------------------

#[cfg(target_os = "ios")]
mod platform {
    use super::*;
    use tauri::{path::BaseDirectory, AppHandle, Manager};

    fn document_root() -> Result<PathBuf, CommandError> {
        dirs::document_dir().ok_or_else(|| io_error("Failed to find the documents folder".into()))
    }

    pub(super) fn app_root() -> Result<PathBuf, CommandError> {
        Ok(document_root()?.join(APP_FOLDER_NAME))
    }

    /// The `Documents` folder of the app's iCloud container, if iCloud Drive
    /// is available.
    fn icloud_documents_root() -> Option<PathBuf> {
        let container = dirs::home_dir()?
            .join("Library")
            .join("Mobile Documents")
            .join(icloud_container_folder(ICLOUD_CONTAINER_ID))
            .join("Documents");
        match fs::create_dir_all(&container) {
            Ok(()) => Some(container),
            Err(err) => {
                tracing::warn!(
                    "iCloud container unavailable ({}): {err}",
                    container.display()
                );
                None
            }
        }
    }

    /// The app folder in Documents, then (if available) in iCloud Drive.
    pub(super) fn storage_roots() -> Result<Vec<PathBuf>, CommandError> {
        let mut roots = vec![app_root()?];
        if let Some(icloud) = icloud_documents_root() {
            let app_dir = icloud.join(APP_FOLDER_NAME);
            match ensure_dir(&app_dir) {
                Ok(()) => roots.push(app_dir),
                Err(err) => tracing::warn!("iCloud app folder unavailable: {err}"),
            }
        }
        Ok(roots)
    }

    /// The `Inbox` folders iOS puts shared files in.
    pub(super) fn inboxes() -> Result<Vec<PathBuf>, CommandError> {
        let mut inboxes = vec![document_root()?.join("Inbox")];
        if let Some(icloud) = icloud_documents_root() {
            inboxes.push(icloud.join("Inbox"));
        }
        Ok(inboxes)
    }

    /// The bundled copy of an example workbook. Tauri bundles
    /// `src-tauri/examples/*.usheet` as resources (`tauri.conf.json`); on
    /// iOS they are copied into the app bundle's `assets` folder.
    pub(super) fn bundled_example(app: &AppHandle, filename: &str) -> Option<PathBuf> {
        [
            format!("examples/{filename}"),
            format!("assets/examples/{filename}"),
        ]
        .iter()
        .filter_map(|candidate| app.path().resolve(candidate, BaseDirectory::Resource).ok())
        .find(|path| path.exists())
    }
}

/// Prepare the app's folders on iOS and seed the example workbooks. Does
/// nothing elsewhere.
#[cfg(target_os = "ios")]
pub fn initialize_environment(app: &tauri::AppHandle) -> Result<(), CommandError> {
    tracing::info!("Initializing iOS filesystem environment");
    let roots = platform::storage_roots()?;
    create_app_folders(&roots)?;
    let examples: Vec<(String, PathBuf)> = crate::commands::example_workbooks()
        .into_iter()
        .filter_map(|(filename, _)| {
            let source = platform::bundled_example(app, &filename);
            if source.is_none() {
                tracing::warn!("Failed to locate bundled example {filename}");
            }
            source.map(|source| (filename, source))
        })
        .collect();
    seed_examples(&examples, &roots);
    Ok(())
}

/// Prepare the app's folders on iOS and seed the example workbooks. Does
/// nothing elsewhere.
#[cfg(not(target_os = "ios"))]
pub fn initialize_environment(_app: &tauri::AppHandle) -> Result<(), CommandError> {
    Ok(())
}

/// The path to open for a workbook at `path`. On iOS a file outside the
/// app's folder is copied into it first (see [`stage_workbook`]); elsewhere
/// the path is returned unchanged.
#[cfg(target_os = "ios")]
pub fn prepare_workbook_path(path: &Path) -> Result<PathBuf, CommandError> {
    tracing::info!("Preparing workbook path: {}", path.display());
    stage_workbook(path, &platform::app_root()?, &platform::storage_roots()?)
}

/// The path to open for a workbook at `path`. On iOS a file outside the
/// app's folder is copied into it first (see [`stage_workbook`]); elsewhere
/// the path is returned unchanged.
#[cfg(not(target_os = "ios"))]
pub fn prepare_workbook_path(path: &Path) -> Result<PathBuf, CommandError> {
    Ok(path.to_path_buf())
}

/// On iOS, import the workbooks other apps have shared with this one (they
/// wait in `Documents/Inbox`) and return the imported paths. Empty
/// elsewhere.
#[cfg(target_os = "ios")]
pub fn import_pending_documents() -> Result<Vec<String>, CommandError> {
    import_inboxes(
        &platform::inboxes()?,
        &platform::app_root()?,
        &platform::storage_roots()?,
    )
}

/// On iOS, import the workbooks other apps have shared with this one (they
/// wait in `Documents/Inbox`) and return the imported paths. Empty
/// elsewhere.
#[cfg(not(target_os = "ios"))]
pub fn import_pending_documents() -> Result<Vec<String>, CommandError> {
    Ok(Vec::new())
}

/// On iOS, the path of an example workbook: the copy seeded into the app's
/// folder, else the bundled file. `None` elsewhere, or when neither exists.
#[cfg(target_os = "ios")]
pub fn example_workbook_path(
    app: &tauri::AppHandle,
    filename: &str,
) -> Result<Option<PathBuf>, CommandError> {
    let roots = platform::storage_roots()?;
    Ok(find_example(&roots, filename).or_else(|| platform::bundled_example(app, filename)))
}

/// On iOS, the path of an example workbook: the copy seeded into the app's
/// folder, else the bundled file. `None` elsewhere, or when neither exists.
#[cfg(not(target_os = "ios"))]
pub fn example_workbook_path(
    _app: &tauri::AppHandle,
    _filename: &str,
) -> Result<Option<PathBuf>, CommandError> {
    Ok(None)
}

/// The event that carries workbooks opened with the app (staged paths) to
/// the frontend.
pub const OPEN_FILES_EVENT: &str = "ios-open-files";

/// Stage the `.usheet` files among `urls` (from `RunEvent::Opened`) and
/// send their paths to the frontend as [`OPEN_FILES_EVENT`].
#[cfg(target_os = "ios")]
pub fn open_urls(app: &tauri::AppHandle, urls: Vec<tauri::Url>) {
    use tauri::Emitter;

    let paths: Vec<String> = urls
        .iter()
        .filter_map(|url| url.to_file_path().ok())
        .filter(|path| is_usheet(path))
        .filter_map(|path| match prepare_workbook_path(&path) {
            Ok(staged) => Some(staged.to_string_lossy().into_owned()),
            Err(err) => {
                tracing::warn!("Failed to open {}: {err}", path.display());
                None
            }
        })
        .collect();
    if !paths.is_empty() {
        if let Err(err) = app.emit(OPEN_FILES_EVENT, paths) {
            tracing::warn!("Failed to send opened files to the frontend: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A fresh, empty directory under the system temp folder.
    fn temp_dir(name: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "unicel-ios-support-{}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn usheet_extension_in_any_case() {
        assert!(is_usheet(Path::new("a/b.usheet")));
        assert!(is_usheet(Path::new("B.USHEET")));
        assert!(!is_usheet(Path::new("b.xlsx")));
        assert!(!is_usheet(Path::new("usheet")));
    }

    #[test]
    fn icloud_folder_name_replaces_dots() {
        assert_eq!(
            icloud_container_folder(ICLOUD_CONTAINER_ID),
            "iCloud~com~unicel~app"
        );
    }

    #[test]
    fn unique_destination_numbers_taken_names() {
        let dir = temp_dir("unique");
        assert_eq!(unique_destination(&dir, "a.usheet"), dir.join("a.usheet"));
        fs::write(dir.join("a.usheet"), "x").unwrap();
        assert_eq!(
            unique_destination(&dir, "a.usheet"),
            dir.join("a (1).usheet")
        );
        fs::write(dir.join("a (1).usheet"), "x").unwrap();
        assert_eq!(
            unique_destination(&dir, "a.usheet"),
            dir.join("a (2).usheet")
        );
        fs::write(dir.join("noext"), "x").unwrap();
        assert_eq!(unique_destination(&dir, "noext"), dir.join("noext (1)"));
    }

    #[test]
    fn staging_copies_outside_files_and_keeps_inside_ones() {
        let base = temp_dir("stage");
        let app = base.join("Documents").join(APP_FOLDER_NAME);
        let mirror = base.join("icloud").join(APP_FOLDER_NAME);
        let roots = vec![app.clone(), mirror.clone()];
        create_app_folders(&roots).unwrap();

        let outside = base.join("shared.usheet");
        fs::write(&outside, "{}").unwrap();
        let staged = stage_workbook(&outside, &app, &roots).unwrap();
        assert!(staged.starts_with(app.canonicalize().unwrap()));
        assert_eq!(staged.file_name().unwrap(), "shared.usheet");
        assert!(outside.exists(), "a file outside an Inbox is left in place");
        assert!(mirror
            .join(IMPORT_FOLDER_NAME)
            .join("shared.usheet")
            .exists());

        // Opening the same file again makes a second copy, not an overwrite.
        let again = stage_workbook(&outside, &app, &roots).unwrap();
        assert_eq!(again.file_name().unwrap(), "shared (1).usheet");

        // A file already inside the app folder is opened where it is.
        assert_eq!(stage_workbook(&staged, &app, &roots).unwrap(), staged);
        // ... also when the folder is named through another path to it.
        #[cfg(unix)]
        {
            let link = base.join("link");
            std::os::unix::fs::symlink(&base, &link).unwrap();
            let via_link = link.join("Documents").join(APP_FOLDER_NAME);
            assert_eq!(stage_workbook(&staged, &via_link, &roots).unwrap(), staged);
        }

        let not_a_workbook = base.join("notes.txt");
        fs::write(&not_a_workbook, "x").unwrap();
        let err = stage_workbook(&not_a_workbook, &app, &roots).unwrap_err();
        assert_eq!(err.kind, ErrorKind::InvalidInput);
    }

    #[test]
    fn inbox_files_are_imported_and_removed() {
        let base = temp_dir("inbox");
        let app = base.join("Documents").join(APP_FOLDER_NAME);
        let roots = vec![app.clone()];
        let inbox = base.join("Documents").join("Inbox");
        fs::create_dir_all(&inbox).unwrap();
        fs::write(inbox.join("b.usheet"), "{}").unwrap();
        fs::write(inbox.join("a.USHEET"), "{}").unwrap();
        fs::write(inbox.join("ignored.txt"), "x").unwrap();

        let missing = base.join("no-such-inbox");
        let imported = import_inboxes(&[missing, inbox.clone()], &app, &roots).unwrap();
        assert_eq!(imported.len(), 2);
        assert!(imported[0].ends_with("a.USHEET"));
        assert!(imported[1].ends_with("b.usheet"));
        assert!(!inbox.join("a.USHEET").exists());
        assert!(!inbox.join("b.usheet").exists());
        assert!(inbox.join("ignored.txt").exists());
    }

    #[test]
    fn examples_are_seeded_once_and_found() {
        let base = temp_dir("examples");
        let bundled = base.join("bundle");
        fs::create_dir_all(&bundled).unwrap();
        fs::write(bundled.join("demo.usheet"), "new").unwrap();
        let roots = vec![base.join("a"), base.join("b")];
        create_app_folders(&roots).unwrap();
        // The second root already has an (edited) copy: it is kept.
        fs::write(
            roots[1].join(EXAMPLES_FOLDER_NAME).join("demo.usheet"),
            "kept",
        )
        .unwrap();

        seed_examples(
            &[("demo.usheet".to_string(), bundled.join("demo.usheet"))],
            &roots,
        );
        let first = roots[0].join(EXAMPLES_FOLDER_NAME).join("demo.usheet");
        assert_eq!(fs::read_to_string(&first).unwrap(), "new");
        assert_eq!(
            fs::read_to_string(roots[1].join(EXAMPLES_FOLDER_NAME).join("demo.usheet")).unwrap(),
            "kept"
        );
        assert_eq!(find_example(&roots, "demo.usheet"), Some(first));
        assert_eq!(find_example(&roots, "other.usheet"), None);
    }

    #[test]
    fn non_ios_entry_points_change_nothing() {
        if cfg!(target_os = "ios") {
            return;
        }
        let path = Path::new("/some/where/book.usheet");
        assert_eq!(prepare_workbook_path(path).unwrap(), path);
        assert!(import_pending_documents().unwrap().is_empty());
    }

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
