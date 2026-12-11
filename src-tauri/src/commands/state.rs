//! Application state shared by the Tauri commands, and the only code that
//! takes its locks.
//!
//! # Locks
//!
//! There are two mutexes:
//!
//! 1. `document`: the open workbook, the file it was loaded from or saved to,
//!    the warnings from loading it, and a generation number that changes
//!    whenever the workbook is replaced. They sit behind one lock because
//!    they change together: no command can see a new workbook with the old
//!    file path or warnings.
//! 2. `recent_files`: the recent-files list.
//!
//! **Lock order:** `document` before `recent_files`. No helper holds both at
//! once today; code that ever needs both must take them in that order.
//!
//! Every access goes through a helper that turns a poisoned lock (a panic
//! while it was held) into a [`CommandError`] of kind `internal`, never a
//! panic. The one exception is [`AppState::replace_workbook`]: it overwrites
//! everything behind the `document` lock, so it recovers a poisoned lock and
//! clears the poison, which lets "New" or "Open" bring a broken session back.

use super::error::CommandError;
use crate::core::workbook::Workbook;
use crate::formats::json::LoadWarning;
use std::sync::{Mutex, MutexGuard};

/// How many recent files are remembered.
pub const RECENT_FILES_CAPACITY: usize = 3;

/// A most-recent-first list of file paths without duplicates, holding at
/// most a fixed number of entries. Kept in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentFiles {
    paths: Vec<String>,
    capacity: usize,
}

impl RecentFiles {
    pub fn new(capacity: usize) -> Self {
        Self {
            paths: Vec::new(),
            capacity,
        }
    }

    /// Put `path` first. An existing entry for it moves to the front; the
    /// oldest entry beyond the capacity is dropped.
    pub fn add(&mut self, path: impl Into<String>) {
        let path = path.into();
        self.paths.retain(|p| p != &path);
        self.paths.insert(0, path);
        self.paths.truncate(self.capacity);
    }

    /// The paths, most recent first.
    pub fn paths(&self) -> &[String] {
        &self.paths
    }
}

impl Default for RecentFiles {
    fn default() -> Self {
        Self::new(RECENT_FILES_CAPACITY)
    }
}

/// Everything that changes when a workbook is created, loaded or saved.
#[derive(Debug, Default)]
struct Document {
    workbook: Option<Workbook>,
    current_file: Option<String>,
    load_warnings: Vec<LoadWarning>,
    /// Changes whenever `workbook` is replaced, so a save that finishes
    /// after a "New" or "Open" does not touch the new workbook.
    generation: u64,
}

/// Which workbook, and which version of it, a snapshot was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp {
    generation: u64,
    revision: u64,
}

/// Application state managed by Tauri. See the module documentation for
/// the locking rules.
#[derive(Debug, Default)]
pub struct AppState {
    document: Mutex<Document>,
    recent_files: Mutex<RecentFiles>,
}

fn poisoned(what: &str) -> CommandError {
    CommandError::internal(format!(
        "The {} is unavailable after an internal error; create or open a workbook to continue",
        what
    ))
}

impl AppState {
    fn document(&self) -> Result<MutexGuard<'_, Document>, CommandError> {
        self.document.lock().map_err(|_| poisoned("open workbook"))
    }

    /// Run `f` with the open workbook. Fails with `no_workbook` if there is
    /// none and `internal` if the lock is poisoned.
    pub fn with_workbook<T>(
        &self,
        f: impl FnOnce(&Workbook) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let document = self.document()?;
        f(document
            .workbook
            .as_ref()
            .ok_or_else(CommandError::no_workbook)?)
    }

    /// Run `f` with the open workbook, mutably. Fails like
    /// [`AppState::with_workbook`].
    pub fn with_workbook_mut<T>(
        &self,
        f: impl FnOnce(&mut Workbook) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut document = self.document()?;
        f(document
            .workbook
            .as_mut()
            .ok_or_else(CommandError::no_workbook)?)
    }

    /// The file the open workbook was loaded from or last saved to.
    pub fn current_file(&self) -> Result<Option<String>, CommandError> {
        Ok(self.document()?.current_file.clone())
    }

    /// What the last load could not read as written (empty after a clean
    /// load or a new workbook).
    pub fn load_warnings(&self) -> Result<Vec<LoadWarning>, CommandError> {
        Ok(self.document()?.load_warnings.clone())
    }

    /// Make `workbook` the open workbook, with its file and load warnings,
    /// in one step. Recovers a poisoned lock (everything behind it is
    /// replaced).
    pub fn replace_workbook(
        &self,
        workbook: Workbook,
        current_file: Option<String>,
        load_warnings: Vec<LoadWarning>,
    ) {
        let mut document = self.document.lock().unwrap_or_else(|poison| {
            self.document.clear_poison();
            poison.into_inner()
        });
        let generation = document.generation.wrapping_add(1);
        *document = Document {
            workbook: Some(workbook),
            current_file,
            load_warnings,
            generation,
        };
    }

    /// Run `f` with the open workbook and return its result with a
    /// [`Stamp`] of the workbook's identity and revision, for
    /// [`AppState::finish_save`].
    pub(super) fn snapshot<T>(
        &self,
        f: impl FnOnce(&Workbook) -> T,
    ) -> Result<(T, Stamp), CommandError> {
        let document = self.document()?;
        let workbook = document
            .workbook
            .as_ref()
            .ok_or_else(CommandError::no_workbook)?;
        let stamp = Stamp {
            generation: document.generation,
            revision: workbook.revision(),
        };
        Ok((f(workbook), stamp))
    }

    /// After the workbook stamped `stamp` was written to `path`: if it is
    /// still the open workbook, remember `path` as its file, and mark it
    /// saved unless it changed while the file was being written.
    pub(super) fn finish_save(&self, stamp: Stamp, path: String) -> Result<(), CommandError> {
        let mut document = self.document()?;
        if document.generation != stamp.generation {
            return Ok(());
        }
        if let Some(workbook) = document.workbook.as_mut() {
            if workbook.revision() == stamp.revision {
                workbook.mark_clean();
            }
        }
        document.current_file = Some(path);
        Ok(())
    }

    /// Run `f` with the recent-files list.
    pub fn with_recent_files<T>(
        &self,
        f: impl FnOnce(&mut RecentFiles) -> T,
    ) -> Result<T, CommandError> {
        let mut recent = self
            .recent_files
            .lock()
            .map_err(|_| poisoned("recent files list"))?;
        Ok(f(&mut recent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_files_are_most_recent_first_without_duplicates() {
        let mut recent = RecentFiles::default();
        assert!(recent.paths().is_empty());
        recent.add("a");
        recent.add("b");
        assert_eq!(recent.paths(), ["b", "a"]);
        recent.add("a");
        assert_eq!(recent.paths(), ["a", "b"], "re-adding moves to the front");
        recent.add("c");
        recent.add("d");
        assert_eq!(recent.paths(), ["d", "c", "a"], "capacity is 3");
        recent.add("c");
        assert_eq!(recent.paths(), ["c", "d", "a"]);
    }

    #[test]
    fn a_save_does_not_clean_a_workbook_changed_or_replaced_meanwhile() {
        let state = AppState::default();
        state.replace_workbook(Workbook::new("a"), None, Vec::new());
        state
            .with_workbook_mut(|wb| {
                wb.add_sheet();
                Ok(())
            })
            .unwrap();

        // Changed between the snapshot and the end of the write.
        let ((), stamp) = state.snapshot(|_| ()).unwrap();
        state
            .with_workbook_mut(|wb| {
                wb.add_sheet();
                Ok(())
            })
            .unwrap();
        state.finish_save(stamp, "a.usheet".into()).unwrap();
        assert!(state.with_workbook(|wb| Ok(wb.is_dirty())).unwrap());
        assert_eq!(state.current_file().unwrap().as_deref(), Some("a.usheet"));

        // Unchanged: marked saved.
        let ((), stamp) = state.snapshot(|_| ()).unwrap();
        state.finish_save(stamp, "a.usheet".into()).unwrap();
        assert!(!state.with_workbook(|wb| Ok(wb.is_dirty())).unwrap());

        // Replaced by another workbook: the new one is left alone.
        state
            .with_workbook_mut(|wb| {
                wb.add_sheet();
                Ok(())
            })
            .unwrap();
        let ((), stamp) = state.snapshot(|_| ()).unwrap();
        let mut other = Workbook::new("b");
        other.add_sheet();
        state.replace_workbook(other, None, Vec::new());
        state.finish_save(stamp, "a.usheet".into()).unwrap();
        assert!(state.with_workbook(|wb| Ok(wb.is_dirty())).unwrap());
        assert_eq!(state.current_file().unwrap(), None);
    }
}
