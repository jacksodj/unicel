import { useState } from 'react';
import type { CellAddress } from '../types/workbook';
import { getCellAddress } from '../lib/address';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';

export interface CellNameOptions {
  addToast: AddToast;
  /** Re-read the dirty flag and undo history after a name changed. */
  refreshDirtyFlag: () => Promise<void>;
}

export interface CellName {
  /** The name of the selected cell, if it has one. */
  name: string | null;
  /** Whether the name box is being edited. */
  isEditing: boolean;
  /** The name box's text while it is edited. */
  editValue: string;
  setEditValue: (value: string) => void;
  /** Look up the name of a cell and show it (null when it has none). */
  lookup: (sheetIndex: number, cellAddress: string) => Promise<void>;
  startEditing: () => void;
  /** Leave the name box without saving (another cell was selected, or an undo). */
  stopEditing: () => void;
  /**
   * Save the name box for `cell` on sheet `sheetIndex`: clearing it deletes
   * the name, a new text renames it (in one step) or creates one.
   */
  save: (cell: CellAddress | null, sheetIndex: number) => Promise<void>;
  /** Escape: leave the name box and forget what was typed. */
  cancel: () => void;
}

/**
 * The name box at the left of the formula bar: the selected cell's named
 * range, and editing it in place. Owns the name shown and the edit; the
 * selection belongs to `useSelectionAndEditing`.
 */
export function useCellName({ addToast, refreshDirtyFlag }: CellNameOptions): CellName {
  const [name, setName] = useState<string | null>(null);
  const [isEditing, setIsEditing] = useState(false);
  const [editValue, setEditValue] = useState('');

  const lookup = async (sheetIndex: number, cellAddress: string) => {
    try {
      setName(await tauriApi.getNamedRangeForCell(sheetIndex, cellAddress));
    } catch (error) {
      console.error('Error fetching named range:', errorMessage(error));
      setName(null);
    }
  };

  const startEditing = () => {
    setIsEditing(true);
    setEditValue(name || '');
  };

  const save = async (cell: CellAddress | null, sheetIndex: number) => {
    if (!cell) {
      setIsEditing(false);
      return;
    }

    const cellAddr = getCellAddress(cell.col, cell.row);
    const trimmedValue = editValue.trim();

    // If value hasn't changed, just cancel editing
    if (trimmedValue === (name || '')) {
      setIsEditing(false);
      return;
    }

    try {
      if (trimmedValue === '') {
        // Delete the named range if empty (user cleared it)
        if (name) {
          await tauriApi.deleteNamedRange(name);
          setName(null);
          addToast('Named range deleted', 'success');
        }
      } else {
        if (name) {
          // Rename in one step, so a rejected name leaves the old one in place
          await tauriApi.renameNamedRange(name, trimmedValue);
        } else {
          await tauriApi.createNamedRange(trimmedValue, sheetIndex, cellAddr);
        }
        setName(trimmedValue);
        addToast('Named range saved', 'success');
      }
      setIsEditing(false);
    } catch (error) {
      addToast(`Failed to save named range: ${errorMessage(error)}`, 'error');
      setIsEditing(false);
    }
    await refreshDirtyFlag();
  };

  const cancel = () => {
    setIsEditing(false);
    setEditValue('');
  };

  return {
    name,
    isEditing,
    editValue,
    setEditValue,
    lookup,
    startEditing,
    stopEditing: () => setIsEditing(false),
    save,
    cancel,
  };
}
