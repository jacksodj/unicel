//! Undo and redo history: two bounded stacks of snapshots, each with a short
//! label that names the change ("Edit B3", "Insert row 4").
//!
//! The history does not know what a snapshot is. The caller records the
//! state from *before* each change; undoing hands that state back to the
//! caller to restore, and the caller hands over the state it replaced, which
//! becomes the redo step (and the other way round for redo). So one change
//! costs one snapshot, and undo and redo always move between whole states.
//!
//! - [`History::record`] pushes a step and clears the redo stack.
//! - At most [`History::capacity`] steps are kept; recording past it drops
//!   the oldest step.
//! - A restore that fails leaves the history as it was.

use std::collections::VecDeque;
use std::fmt;

/// How many steps a [`History`] keeps by default.
pub const DEFAULT_HISTORY_CAPACITY: usize = 100;

/// One step: what the change was called, and the state on the other side
/// of it (the state before the change on the undo stack, after it on the
/// redo stack).
struct Step<S> {
    label: String,
    snapshot: S,
}

/// Bounded undo and redo stacks of snapshots `S`. See the module
/// documentation.
pub struct History<S> {
    /// Oldest first; the next step to undo is at the back.
    undo: VecDeque<Step<S>>,
    /// The next step to redo is at the end.
    redo: Vec<Step<S>>,
    capacity: usize,
}

impl<S> History<S> {
    /// An empty history that keeps at most `capacity` undo steps.
    pub fn new(capacity: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            capacity,
        }
    }

    /// The most undo steps kept.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Record a change: `before` is the state before it, `label` names it.
    /// Clears the redo stack; drops the oldest step beyond the capacity.
    pub fn record(&mut self, label: impl Into<String>, before: S) {
        self.redo.clear();
        self.push_undo(Step {
            label: label.into(),
            snapshot: before,
        });
    }

    fn push_undo(&mut self, step: Step<S>) {
        self.undo.push_back(step);
        while self.undo.len() > self.capacity {
            self.undo.pop_front();
        }
    }

    /// Undo the latest step. `restore` receives the state to go back to,
    /// puts it in place and returns the state it replaced, which becomes the
    /// redo step. Returns the step's label, `Ok(None)` if there is nothing
    /// to undo, or `restore`'s error (the history is then unchanged).
    pub fn undo<E>(
        &mut self,
        restore: impl FnOnce(&S) -> Result<S, E>,
    ) -> Result<Option<String>, E> {
        let Some(step) = self.undo.pop_back() else {
            return Ok(None);
        };
        match restore(&step.snapshot) {
            Ok(replaced) => {
                self.redo.push(Step {
                    label: step.label.clone(),
                    snapshot: replaced,
                });
                Ok(Some(step.label))
            }
            Err(error) => {
                self.undo.push_back(step);
                Err(error)
            }
        }
    }

    /// Redo the latest undone step; the mirror image of [`History::undo`].
    pub fn redo<E>(
        &mut self,
        restore: impl FnOnce(&S) -> Result<S, E>,
    ) -> Result<Option<String>, E> {
        let Some(step) = self.redo.pop() else {
            return Ok(None);
        };
        match restore(&step.snapshot) {
            Ok(replaced) => {
                self.push_undo(Step {
                    label: step.label.clone(),
                    snapshot: replaced,
                });
                Ok(Some(step.label))
            }
            Err(error) => {
                self.redo.push(step);
                Err(error)
            }
        }
    }

    /// Forget every step.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The label of the step [`History::undo`] would undo.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|step| step.label.as_str())
    }

    /// The label of the step [`History::redo`] would redo.
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| step.label.as_str())
    }

    /// How many steps can be undone.
    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// How many steps can be redone.
    pub fn redo_len(&self) -> usize {
        self.redo.len()
    }
}

impl<S> Default for History<S> {
    /// An empty history with [`DEFAULT_HISTORY_CAPACITY`].
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_CAPACITY)
    }
}

/// Shows the labels, not the snapshots (which can be whole workbooks).
impl<S> fmt::Debug for History<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let labels = |steps: &mut dyn Iterator<Item = &Step<S>>| -> Vec<String> {
            steps.map(|step| step.label.clone()).collect()
        };
        f.debug_struct("History")
            .field("undo", &labels(&mut self.undo.iter()))
            .field("redo", &labels(&mut self.redo.iter()))
            .field("capacity", &self.capacity)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A document that is just a number; `restore` swaps it in.
    struct Doc {
        value: i32,
        history: History<i32>,
    }

    impl Doc {
        fn new() -> Self {
            Self {
                value: 0,
                history: History::default(),
            }
        }

        fn set(&mut self, value: i32) {
            self.history.record(format!("Set {}", value), self.value);
            self.value = value;
        }

        fn undo(&mut self) -> Option<String> {
            let value = &mut self.value;
            self.history
                .undo(|snapshot| Ok::<_, ()>(std::mem::replace(value, *snapshot)))
                .unwrap()
        }

        fn redo(&mut self) -> Option<String> {
            let value = &mut self.value;
            self.history
                .redo(|snapshot| Ok::<_, ()>(std::mem::replace(value, *snapshot)))
                .unwrap()
        }
    }

    #[test]
    fn undo_and_redo_walk_back_and_forth_in_order() {
        let mut doc = Doc::new();
        assert!(!doc.history.can_undo());
        assert_eq!(doc.undo(), None);
        doc.set(1);
        doc.set(2);
        doc.set(3);
        assert_eq!(doc.history.undo_label(), Some("Set 3"));
        assert_eq!(doc.history.redo_label(), None);

        assert_eq!(doc.undo().as_deref(), Some("Set 3"));
        assert_eq!(doc.value, 2);
        assert_eq!(doc.undo().as_deref(), Some("Set 2"));
        assert_eq!(doc.value, 1);
        assert_eq!(doc.history.undo_label(), Some("Set 1"));
        assert_eq!(doc.history.redo_label(), Some("Set 2"));

        assert_eq!(doc.redo().as_deref(), Some("Set 2"));
        assert_eq!(doc.value, 2);
        assert_eq!(doc.redo().as_deref(), Some("Set 3"));
        assert_eq!(doc.value, 3);
        assert_eq!(doc.redo(), None, "nothing left to redo");

        assert_eq!(doc.undo().as_deref(), Some("Set 3"));
        assert_eq!(doc.undo().as_deref(), Some("Set 2"));
        assert_eq!(doc.undo().as_deref(), Some("Set 1"));
        assert_eq!(doc.value, 0);
        assert_eq!(doc.undo(), None, "nothing left to undo");
        assert_eq!(doc.value, 0);
        assert_eq!((doc.history.undo_len(), doc.history.redo_len()), (0, 3));
    }

    #[test]
    fn a_new_change_clears_the_redo_stack() {
        let mut doc = Doc::new();
        doc.set(1);
        doc.set(2);
        doc.undo();
        assert!(doc.history.can_redo());
        doc.set(5);
        assert!(!doc.history.can_redo());
        assert_eq!(doc.redo(), None);
        assert_eq!(doc.undo().as_deref(), Some("Set 5"));
        assert_eq!(doc.value, 1);
    }

    #[test]
    fn only_the_latest_steps_up_to_the_capacity_are_kept() {
        let mut doc = Doc::new();
        doc.history = History::new(3);
        for value in 1..=5 {
            doc.set(value);
        }
        assert_eq!(doc.history.undo_len(), 3);
        assert_eq!(doc.undo().as_deref(), Some("Set 5"));
        assert_eq!(doc.undo().as_deref(), Some("Set 4"));
        assert_eq!(doc.undo().as_deref(), Some("Set 3"));
        assert_eq!(doc.undo(), None);
        assert_eq!(doc.value, 2, "the steps before the oldest kept are gone");

        // Redoing everything stays within the capacity.
        while doc.redo().is_some() {}
        assert_eq!(doc.value, 5);
        assert_eq!(doc.history.undo_len(), 3);
    }

    #[test]
    fn the_default_capacity_is_one_hundred() {
        let mut history = History::default();
        assert_eq!(history.capacity(), DEFAULT_HISTORY_CAPACITY);
        assert_eq!(DEFAULT_HISTORY_CAPACITY, 100);
        for i in 0..150 {
            history.record(format!("Step {}", i), i);
        }
        assert_eq!(history.undo_len(), 100);
        assert_eq!(history.undo_label(), Some("Step 149"));
    }

    #[test]
    fn a_failed_restore_leaves_the_history_unchanged() {
        let mut history = History::default();
        history.record("Edit A1", 1);
        let result = history.undo(|_| Err::<i32, _>("broken"));
        assert_eq!(result, Err("broken"));
        assert_eq!(history.undo_label(), Some("Edit A1"));
        assert!(!history.can_redo());

        assert_eq!(history.undo(|_| Ok::<_, ()>(2)), Ok(Some("Edit A1".into())));
        let result = history.redo(|_| Err::<i32, _>("broken"));
        assert_eq!(result, Err("broken"));
        assert_eq!(history.redo_label(), Some("Edit A1"));
        assert!(!history.can_undo());
    }

    #[test]
    fn clear_forgets_everything_and_debug_shows_labels() {
        let mut history = History::default();
        history.record("Edit A1", 1);
        history.record("Edit A2", 2);
        history.undo(|_| Ok::<_, ()>(3)).unwrap();
        let debug = format!("{:?}", history);
        assert!(
            debug.contains("Edit A1") && debug.contains("Edit A2"),
            "{debug}"
        );
        history.clear();
        assert!(!history.can_undo() && !history.can_redo());
        assert_eq!(history.undo_label(), None);
        assert_eq!(history.redo_label(), None);
    }
}
