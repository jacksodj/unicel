import { useEffect, useRef } from 'react';
import type { CellAddress } from '../types/workbook';
import type { HistoryState } from '../api/tauri';
import { isKeyForAnotherControl } from '../lib/keyboard';

/** What the app's shortcuts need to know and do, as of the latest render. */
export interface AppShortcuts {
  selectedCell: CellAddress | null;
  editingCell: CellAddress | null;
  historyState: HistoryState;
  undo: () => void;
  redo: () => void;
  /** Ctrl+Tab and Ctrl+Shift+Tab. */
  cycleSheet: (direction: 1 | -1) => void;
  save: () => void;
  saveAs: () => void;
  open: () => void;
  newWorkbook: () => void;
  /** Delete or Backspace on a selected cell that is not being edited. */
  clearCell: (address: CellAddress) => void;
}

/**
 * The application's keyboard shortcuts, heard on `document`: Ctrl/Cmd+Z
 * undo, Ctrl/Cmd+Y or Ctrl/Cmd+Shift+Z redo, Ctrl/Cmd+Tab between sheets,
 * Ctrl/Cmd+S save, Ctrl/Cmd+Shift+S save as, Ctrl/Cmd+O open, Ctrl/Cmd+N
 * new, and Delete or Backspace to clear the selected cell. Undo, redo and
 * clearing leave keys typed in the cell editor, the formula bar, another
 * text field or a dialog to that control. The listener is registered once
 * and always calls the latest `shortcuts`, so it sees current state
 * without re-subscribing. Owns no state.
 */
export function useAppShortcuts(shortcuts: AppShortcuts): void {
  const latest = useRef(shortcuts);
  useEffect(() => {
    latest.current = shortcuts;
  });

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const s = latest.current;
      // Check for Ctrl/Cmd key combinations
      const isMod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();

      if (isMod && !e.altKey && (key === 'z' || key === 'y')) {
        // Ctrl/Cmd+Z undoes; Ctrl/Cmd+Y and Ctrl/Cmd+Shift+Z redo. In the cell
        // editor, the formula bar, any other text field or a dialog the keys
        // belong to that control (the browser's own text undo).
        if (s.editingCell || isKeyForAnotherControl(e)) return;
        e.preventDefault();
        const redo = key === 'y' || e.shiftKey;
        if (redo ? s.historyState.can_redo : s.historyState.can_undo) {
          if (redo) s.redo();
          else s.undo();
        }
      } else if (isMod && e.key === 'Tab') {
        // Ctrl+Tab (or Cmd+Tab on Mac) cycles through sheet tabs
        e.preventDefault();
        s.cycleSheet(e.shiftKey ? -1 : 1);
      } else if (isMod && e.key === 's') {
        e.preventDefault();
        s.save();
      } else if (isMod && e.shiftKey && e.key === 'S') {
        e.preventDefault();
        s.saveAs();
      } else if (isMod && e.key === 'o') {
        e.preventDefault();
        s.open();
      } else if (isMod && e.key === 'n') {
        e.preventDefault();
        s.newWorkbook();
      } else if (
        (e.key === 'Delete' || e.key === 'Backspace') &&
        s.selectedCell &&
        !s.editingCell &&
        !isKeyForAnotherControl(e)
      ) {
        // Clear selected cell when Delete or Backspace is pressed (not in
        // edit mode, and not while typing in the formula bar or a dialog)
        e.preventDefault();
        s.clearCell(s.selectedCell);
      }
    };

    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, []);
}
