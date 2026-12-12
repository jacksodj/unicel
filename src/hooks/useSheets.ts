import { useState } from 'react';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';
import type { WorkbookView } from './useWorkbookView';

export interface SheetsOptions {
  /** The sheet list and the reload that follows each sheet command. */
  view: Pick<WorkbookView, 'sheetNames' | 'activeSheetIndex' | 'reload'>;
  addToast: AddToast;
  /** Called after switching sheets (to clear the selection). */
  onSheetChanged: () => void;
}

export interface Sheets {
  sheetNames: string[];
  activeSheetIndex: number;
  /** Show another sheet (and make it the backend's active sheet). */
  change: (index: number) => Promise<void>;
  /** Ctrl+Tab: show the next sheet, or the previous one with `-1`. */
  cycle: (direction: 1 | -1) => void;
  /** Add a sheet and show it. */
  add: () => Promise<void>;
  /** Delete a sheet, asking first if it holds data. */
  remove: (index: number, sheetName: string) => Promise<void>;
  /** The tab being renamed, if any, and the text typed for its name. */
  renamingIndex: number | null;
  renameValue: string;
  setRenameValue: (value: string) => void;
  startRename: (index: number, currentName: string) => void;
  /** Rename the tab to the text typed; an empty name cancels instead. */
  commitRename: () => Promise<void>;
  cancelRename: () => void;
}

/**
 * The sheet tabs: switching, adding, renaming and deleting sheets. Owns the
 * rename in progress; the sheet list itself is the workbook view's, which
 * every command here reloads.
 */
export function useSheets({ view, addToast, onSheetChanged }: SheetsOptions): Sheets {
  const [renamingIndex, setRenamingIndex] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const { sheetNames, activeSheetIndex, reload } = view;

  const change = async (index: number) => {
    try {
      await tauriApi.setActiveSheet(index);
      await reload(index);
      onSheetChanged(); // Clear selection when switching sheets
    } catch (error) {
      addToast(`Failed to switch sheet: ${errorMessage(error)}`, 'error');
    }
  };

  const cycle = (direction: 1 | -1) => {
    if (sheetNames.length > 1) {
      change((activeSheetIndex + direction + sheetNames.length) % sheetNames.length);
    }
  };

  const add = async () => {
    try {
      const newIndex = await tauriApi.addSheet();
      await tauriApi.setActiveSheet(newIndex); // Switch to new sheet
      await reload(newIndex); // Reload sheet names and the new sheet's cells
      addToast('New sheet created', 'success');
    } catch (error) {
      addToast(`Failed to add sheet: ${errorMessage(error)}`, 'error');
    }
  };

  const startRename = (index: number, currentName: string) => {
    setRenamingIndex(index);
    setRenameValue(currentName);
  };

  const commitRename = async () => {
    // The backend accepts an empty name; clearing the tab's text and
    // pressing Enter means "never mind", as Escape does.
    if (renamingIndex === null || !renameValue.trim()) {
      setRenamingIndex(null);
      return;
    }

    try {
      await tauriApi.renameSheet(renamingIndex, renameValue.trim());
      await reload(activeSheetIndex); // Reload to get updated sheet names
      setRenamingIndex(null);
      addToast('Sheet renamed successfully', 'success');
    } catch (error) {
      addToast(`Failed to rename sheet: ${errorMessage(error)}`, 'error');
      setRenamingIndex(null);
    }
  };

  // The tab hides its delete button when it is the only one; the backend
  // refuses to delete the last sheet, and its error is what is shown.
  const remove = async (index: number, sheetName: string) => {
    try {
      // Only ask when the sheet has data
      const hasData = await tauriApi.sheetHasData(index);
      if (
        hasData &&
        !confirm(
          `Are you sure you want to delete sheet "${sheetName}"? You can undo this with Undo.`
        )
      ) {
        return;
      }

      await tauriApi.deleteSheet(index);
      await reload(); // Reload to get updated sheet names and active sheet
      addToast('Sheet deleted successfully', 'success');
    } catch (error) {
      addToast(`Failed to delete sheet: ${errorMessage(error)}`, 'error');
    }
  };

  return {
    sheetNames,
    activeSheetIndex,
    change,
    cycle,
    add,
    remove,
    renamingIndex,
    renameValue,
    setRenameValue,
    startRename,
    commitRename,
    cancelRename: () => setRenamingIndex(null),
  };
}
