//! Application state shared by the Tauri commands, and the only code that
//! takes its locks.
//!
//! # Locks
//!
//! There are two mutexes:
//!
//! 1. `document`: the open workbook, the file it was loaded from or saved to,
//!    the warnings from loading it, its undo history, and a generation
//!    number that changes whenever the workbook is replaced. They sit behind
//!    one lock because they change together: no command can see a new
//!    workbook with the old file path, warnings or history.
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
//!
//! # Undo
//!
//! A command that changes the workbook goes through
//! [`AppState::edit_workbook`], the one place that records undo steps: it
//! snapshots the workbook, runs the change, and keeps the snapshot as an
//! undo step only if the change succeeded and advanced
//! [`Workbook::revision`]. A snapshot is the workbook's file form
//! ([`WorkbookFile`]): everything a save keeps, which is everything a user
//! can change. Restoring one rebuilds the workbook as loading a file does
//! (dependencies registered, every sheet recalculated) and marks it
//! unsaved. Replacing the workbook (New, Open) starts an empty history.

use super::error::CommandError;
use crate::core::history::History;
use crate::core::workbook::Workbook;
use crate::formats::json::{LoadWarning, WorkbookFile};
use serde::Serialize;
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
    /// Undo and redo steps for `workbook`; empty when it is replaced.
    history: History<Snapshot>,
    /// Changes whenever `workbook` is replaced, so a save that finishes
    /// after a "New" or "Open" does not touch the new workbook.
    generation: u64,
}

/// A whole workbook as it was at one moment, for undo and redo.
///
/// `Workbook` cannot be cloned (each sheet owns a unit library), so the
/// snapshot is the workbook's file form, kept in memory (never as JSON
/// text, so numbers keep every bit), plus its creation time, which the file
/// form would otherwise replace with "now" for a workbook never saved.
#[derive(Debug)]
struct Snapshot {
    file: WorkbookFile,
    created_at: Option<String>,
}

impl Snapshot {
    fn of(workbook: &Workbook) -> Self {
        Self {
            file: WorkbookFile::from_workbook(workbook),
            created_at: workbook.created_at().map(str::to_string),
        }
    }

    /// The workbook this snapshot holds, rebuilt and recalculated as a load
    /// does, marked unsaved with a revision past `replaced`'s.
    fn restore(&self, replaced: &Workbook) -> Result<Workbook, CommandError> {
        let (mut workbook, _warnings) = self.file.to_workbook_with_warnings().map_err(|error| {
            CommandError::internal(format!("Could not restore the workbook: {}", error))
        })?;
        workbook.set_created_at(self.created_at.clone());
        workbook.mark_changed_after(replaced.revision());
        Ok(workbook)
    }
}

/// What Undo and Redo would do (`get_history_state`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
    /// The label of the step Undo would undo ("Edit B3").
    pub undo_label: Option<String>,
    /// The label of the step Redo would redo.
    pub redo_label: Option<String>,
}

/// Which way [`AppState::step_history`] moves.
#[derive(Debug, Clone, Copy)]
enum Direction {
    Undo,
    Redo,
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

    /// Change the open workbook as one undoable step named `label`.
    ///
    /// `label` is computed from the workbook before the change. If `f`
    /// succeeds and advanced [`Workbook::revision`], the workbook as it was
    /// before becomes an undo step (and the redo steps are dropped); if `f`
    /// fails or changed nothing, the history is untouched, and whatever a
    /// failing `f` had already changed is put back. Fails like
    /// [`AppState::with_workbook`].
    pub fn edit_workbook<T>(
        &self,
        label: impl FnOnce(&Workbook) -> String,
        f: impl FnOnce(&mut Workbook) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut document = self.document()?;
        let Document {
            workbook, history, ..
        } = &mut *document;
        let workbook = workbook.as_mut().ok_or_else(CommandError::no_workbook)?;
        let label = label(workbook);
        let before = Snapshot::of(workbook);
        let revision = workbook.revision();
        match f(workbook) {
            Ok(result) => {
                if workbook.revision() != revision {
                    history.record(label, before);
                }
                Ok(result)
            }
            Err(error) => {
                // A command that failed part-way leaves nothing behind.
                if workbook.revision() != revision {
                    if let Ok(restored) = before.restore(workbook) {
                        *workbook = restored;
                    }
                }
                Err(error)
            }
        }
    }

    /// Undo the latest step: the workbook goes back to how it was before
    /// it. Returns the step's label; `invalid_input` "Nothing to undo" if
    /// there is none.
    pub fn undo(&self) -> Result<String, CommandError> {
        self.step_history(Direction::Undo)
    }

    /// Redo the latest undone step. Returns its label; `invalid_input`
    /// "Nothing to redo" if there is none.
    pub fn redo(&self) -> Result<String, CommandError> {
        self.step_history(Direction::Redo)
    }

    fn step_history(&self, direction: Direction) -> Result<String, CommandError> {
        let mut document = self.document()?;
        let Document {
            workbook, history, ..
        } = &mut *document;
        let workbook = workbook.as_mut().ok_or_else(CommandError::no_workbook)?;
        let restore = |snapshot: &Snapshot| -> Result<Snapshot, CommandError> {
            let restored = snapshot.restore(workbook)?;
            let replaced = Snapshot::of(workbook);
            *workbook = restored;
            Ok(replaced)
        };
        let (label, nothing) = match direction {
            Direction::Undo => (history.undo(restore)?, "Nothing to undo"),
            Direction::Redo => (history.redo(restore)?, "Nothing to redo"),
        };
        label.ok_or_else(|| CommandError::invalid_input(nothing))
    }

    /// Whether Undo and Redo can run, and what they would undo or redo.
    pub fn history_state(&self) -> Result<HistoryState, CommandError> {
        let document = self.document()?;
        if document.workbook.is_none() {
            return Err(CommandError::no_workbook());
        }
        let history = &document.history;
        Ok(HistoryState {
            can_undo: history.can_undo(),
            can_redo: history.can_redo(),
            undo_label: history.undo_label().map(str::to_string),
            redo_label: history.redo_label().map(str::to_string),
        })
    }

    /// Run `f` with the open workbook, mutably, outside the undo history.
    /// For changes that are not undoable (switching the active sheet); a
    /// change to content or structure goes through
    /// [`AppState::edit_workbook`]. Fails like [`AppState::with_workbook`].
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
    /// in one step, with an empty undo history. Recovers a poisoned lock
    /// (everything behind it is replaced).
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
            history: History::default(),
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
    fn a_save_that_finishes_after_an_undo_leaves_the_workbook_unsaved() {
        let state = AppState::default();
        state.replace_workbook(Workbook::new("a"), None, Vec::new());
        state
            .edit_workbook(
                |_| "Add sheet".to_string(),
                |wb| {
                    wb.add_sheet();
                    Ok(())
                },
            )
            .unwrap();

        // The save snapshots the two-sheet workbook; an undo lands before
        // the file is written.
        let ((), stamp) = state.snapshot(|_| ()).unwrap();
        assert_eq!(state.undo().unwrap(), "Add sheet");
        state.finish_save(stamp, "a.usheet".into()).unwrap();
        assert!(state.with_workbook(|wb| Ok(wb.is_dirty())).unwrap());
        assert_eq!(state.with_workbook(|wb| Ok(wb.sheet_count())).unwrap(), 1);
        assert_eq!(state.current_file().unwrap().as_deref(), Some("a.usheet"));
    }

    #[test]
    fn only_successful_changes_are_recorded() {
        let state = AppState::default();
        state.replace_workbook(Workbook::new("a"), None, Vec::new());
        let failed = state.edit_workbook(
            |_| "Fail".to_string(),
            |wb| -> Result<(), CommandError> {
                wb.add_sheet();
                Err(CommandError::invalid_input("rejected"))
            },
        );
        assert!(failed.is_err());
        // What the failed command had already done is put back.
        assert_eq!(state.with_workbook(|wb| Ok(wb.sheet_count())).unwrap(), 1);
        state
            .edit_workbook(|_| "Nothing".to_string(), |_| Ok(()))
            .unwrap();
        assert!(!state.history_state().unwrap().can_undo);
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
