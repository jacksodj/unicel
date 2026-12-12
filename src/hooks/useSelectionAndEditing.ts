import { useState } from 'react';
import type { Cell, CellAddress } from '../types/workbook';
import { getCellAddress } from '../lib/address';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';
import type { ShownSheet } from './useWorkbookView';

export interface SelectionAndEditingOptions {
  /** The cells of the sheet shown (for the text an edit starts with). */
  cells: Map<string, Cell>;
  /** The sheet shown; edits are written to it. */
  activeSheetIndex: number;
  /** Reload the shown sheet after a write (it recalculates other cells). */
  reload: (sheetIndex?: number) => Promise<ShownSheet | null>;
  addToast: AddToast;
}

export interface SelectionAndEditing {
  selectedCell: CellAddress | null;
  setSelectedCell: (address: CellAddress | null) => void;
  /** The cell whose in-cell editor is open, if any. */
  editingCell: CellAddress | null;
  /** The edit text, shared by the formula bar and the in-cell editor. */
  editValue: string;
  setEditValue: (value: string) => void;
  /** The text the current edit started with. */
  editStartValue: string;
  /** Select a cell without editing it; the formula bar shows its edit text. */
  select: (address: CellAddress) => void;
  /** Open the in-cell editor on a cell, starting from its edit text. */
  startEdit: (address: CellAddress) => void;
  /** Write `value` to the cell (as `set_cell`), reload, and close the editor. */
  commit: (address: CellAddress, value: string) => Promise<void>;
  /** Close the editor without writing; the cell stays selected. */
  cancel: (address: CellAddress) => void;
  /** Commit the formula bar's text to the selected cell. */
  commitFormulaBar: () => void;
  /** Close the editor (after an undo or redo). */
  stopEditing: () => void;
  /** Show the selected cell's edit text from freshly loaded cells. */
  showSelectedCellText: (cells: Map<string, Cell>) => void;
  /** The unit of the selected cell, for the status bar. */
  selectedCellUnit: string | undefined;
}

/**
 * The selected cell and the edit in progress. Owns the selection, the
 * editor (which cell, its text, the text it started with) and whether a
 * commit keeps the unit of the cell it overwrites (`keepUnit`).
 */
export function useSelectionAndEditing({
  cells,
  activeSheetIndex,
  reload,
  addToast,
}: SelectionAndEditingOptions): SelectionAndEditing {
  const [selectedCell, setSelectedCell] = useState<CellAddress | null>(null);
  const [editingCell, setEditingCell] = useState<CellAddress | null>(null);
  const [editValue, setEditValue] = useState('');
  // Whether committing the edit keeps the unit of the cell it overwrites (a
  // bare number typed over "10 m" stays in metres; the backend applies the
  // rule). Set when an edit starts in a cell; a value typed in the formula
  // bar for a cell selected without editing it is taken as typed.
  const [keepUnit, setKeepUnit] = useState(false);
  // The text the current edit started with, so the grid can tell whether it
  // was modified. Captured when the edit starts.
  const [editStartValue, setEditStartValue] = useState('');

  const editTextOf = (address: CellAddress, from: Map<string, Cell> = cells) =>
    from.get(getCellAddress(address.col, address.row))?.editText ?? '';

  const select = (address: CellAddress) => {
    setSelectedCell(address);
    setEditingCell(null); // Stop editing when selecting a different cell
    setKeepUnit(false);
    setEditValue(editTextOf(address));
  };

  const commit = async (address: CellAddress, value: string) => {
    const cellAddr = getCellAddress(address.col, address.row);

    try {
      // Set the cell (backend will recalculate all dependent cells, and
      // decides whether a bare number keeps the cell's unit)
      await tauriApi.setCell(cellAddr, value, activeSheetIndex, keepUnit);

      // Reload all cells from backend to get recalculated values
      await reload(activeSheetIndex);

      setEditingCell(null);
      setSelectedCell(address);
      setKeepUnit(false);
    } catch (error) {
      addToast(`Failed to set cell: ${errorMessage(error)}`, 'error');
      setEditingCell(null);
      setKeepUnit(false);
    }
  };

  // Leaving edit mode without committing must not touch the cell.
  const cancel = (address: CellAddress) => {
    setEditingCell(null);
    setSelectedCell(address);
    setKeepUnit(false);
  };

  const startEdit = (address: CellAddress) => {
    // Initialize formula bar with cell's current value when editing starts
    const initialValue = editTextOf(address);
    setKeepUnit(true);
    setEditStartValue(initialValue);
    setEditValue(initialValue);
    setEditingCell(address);
  };

  const commitFormulaBar = () => {
    if (selectedCell) {
      commit(selectedCell, editValue);
    }
  };

  const stopEditing = () => {
    setEditingCell(null);
    setKeepUnit(false);
  };

  const showSelectedCellText = (fresh: Map<string, Cell>) => {
    if (selectedCell) setEditValue(editTextOf(selectedCell, fresh));
  };

  const selectedEntry = selectedCell
    ? cells.get(getCellAddress(selectedCell.col, selectedCell.row))
    : undefined;

  return {
    selectedCell,
    setSelectedCell,
    editingCell,
    editValue,
    setEditValue,
    editStartValue,
    select,
    startEdit,
    commit,
    cancel,
    commitFormulaBar,
    stopEditing,
    showSelectedCellText,
    selectedCellUnit: selectedCell
      ? selectedEntry?.storageUnit || selectedEntry?.displayUnit
      : undefined,
  };
}
