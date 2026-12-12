import { useEffect, type MutableRefObject, type RefObject } from 'react';
import type { CellAddress } from '../types/workbook';
import { colLetterToNumber, colNumberToLetter } from '../lib/address';
import { isKeyForAnotherControl } from '../lib/keyboard';

export interface GridKeyboardOptions {
  /** The latest selected cell (a ref, so the listener never reads a stale one). */
  selectedCellRef: MutableRefObject<CellAddress | null | undefined>;
  /** The cell being edited; while there is one the editor has the keys. */
  editingCell: CellAddress | null | undefined;
  /** The grid's own cell editor, whose keys are not another control's. */
  editorRef: RefObject<HTMLInputElement>;
  rowCount: number;
  colCount: number;
  /** Move the shown selection at once, ahead of `onCellSelect`. */
  setLocalSelectedCell: (address: CellAddress) => void;
  onCellSelect?: (address: CellAddress) => void;
  /** Start editing a cell (Enter, F2, or a printable key). */
  onCellDoubleClick?: (address: CellAddress) => void;
  onEditValueChange?: (value: string) => void;
}

/**
 * The grid's keys while no cell is being edited, heard on `document`:
 * arrows move the selection (stopping at the edges), Enter and F2 start an
 * edit, and a printable key starts an edit that begins with that
 * character. Keys meant for another control (the formula bar, a dialog, a
 * menu) are left alone. Owns no state.
 */
export function useGridKeyboard({
  selectedCellRef,
  editingCell,
  editorRef,
  rowCount,
  colCount,
  setLocalSelectedCell,
  onCellSelect,
  onCellDoubleClick,
  onEditValueChange,
}: GridKeyboardOptions): void {
  useEffect(() => {
    const handleGlobalKeyDown = (e: KeyboardEvent) => {
      // Only handle navigation when not editing and a cell is selected
      // Use ref to get the current value without stale closure issues
      const currentSelectedCell = selectedCellRef.current;
      if (editingCell || !currentSelectedCell || !onCellSelect) return;
      // Keys typed into the formula bar, a dialog or a menu are not the grid's.
      if (isKeyForAnotherControl(e, editorRef.current)) return;

      const currentColNum = colLetterToNumber(currentSelectedCell.col);
      let newCol: string | null = null;
      let newRow: number | null = null;

      switch (e.key) {
        case 'ArrowUp':
          e.preventDefault();
          newCol = currentSelectedCell.col;
          newRow = Math.max(1, currentSelectedCell.row - 1);
          break;
        case 'ArrowDown':
          e.preventDefault();
          newCol = currentSelectedCell.col;
          newRow = Math.min(rowCount, currentSelectedCell.row + 1);
          break;
        case 'ArrowLeft':
          e.preventDefault();
          newCol = colNumberToLetter(Math.max(1, currentColNum - 1));
          newRow = currentSelectedCell.row;
          break;
        case 'ArrowRight':
          e.preventDefault();
          newCol = colNumberToLetter(Math.min(colCount, currentColNum + 1));
          newRow = currentSelectedCell.row;
          break;
        case 'Enter':
        case 'F2':
          // Start editing on Enter or F2 (with existing content)
          if (onCellDoubleClick) {
            e.preventDefault();
            onCellDoubleClick(currentSelectedCell);
          }
          return;
        default:
          // For regular printable characters, start editing with that character
          // Ignore special keys and modifier combinations
          if (
            e.key.length === 1 &&
            !e.ctrlKey &&
            !e.metaKey &&
            !e.altKey &&
            onCellDoubleClick &&
            onEditValueChange
          ) {
            e.preventDefault();
            // Start editing and set the typed character as initial value
            onCellDoubleClick(currentSelectedCell);
            // Set the value in the next tick after edit mode is activated
            setTimeout(() => onEditValueChange(e.key), 0);
          }
          return;
      }

      // Only call onCellSelect if we have a new position
      if (newCol !== null && newRow !== null) {
        const newAddress = { col: newCol, row: newRow };
        // Optimistically update local state immediately for instant visual feedback
        setLocalSelectedCell(newAddress);
        // Then call parent callback
        onCellSelect(newAddress);
      }
    };

    // Attach to document so we catch all keyboard events
    document.addEventListener('keydown', handleGlobalKeyDown);
    return () => document.removeEventListener('keydown', handleGlobalKeyDown);
  }, [
    editingCell,
    onCellSelect,
    onCellDoubleClick,
    onEditValueChange,
    rowCount,
    colCount,
    selectedCellRef,
    editorRef,
    setLocalSelectedCell,
  ]);
}
