import { useEffect, useRef, useState, type RefObject } from 'react';
import type { CellAddress } from '../types/workbook';
import { colLetterToNumber, colNumberToLetter, getCellAddress } from '../lib/address';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';

export interface CellEditorOptions {
  editingCell: CellAddress | null | undefined;
  editValue: string;
  /** The text the edit started with; the edit is modified while they differ. */
  editStartValue: string;
  /** The sheet shown; a picked cell's name is looked up on it. */
  activeSheetIndex: number;
  rowCount: number;
  colCount: number;
  /** Move the shown selection at once, ahead of `onCellSelect`. */
  setLocalSelectedCell: (address: CellAddress) => void;
  onCellSelect?: (address: CellAddress) => void;
  onCellEdit?: (address: CellAddress, value: string) => void;
  onCancelEdit?: (address: CellAddress) => void;
  onCellDoubleClick?: (address: CellAddress) => void;
  onEditValueChange?: (value: string) => void;
}

export interface CellEditor {
  /** The cell editor's input element. */
  inputRef: RefObject<HTMLInputElement>;
  /** The cell the formula picker points at, if it is active. */
  pickerCell: CellAddress | null;
  /** Whether a click on a cell picks it into the formula being edited. */
  isPicking: boolean;
  /** Append a reference to a cell (its name if it has one) to the formula. */
  insertCellReference: (col: string, row: number) => Promise<void>;
  /** Key handling for the editor of the cell at (`col`, `row`). */
  handleKeyDown: (e: React.KeyboardEvent, col: string, row: number) => void;
  handleInputChange: (value: string) => void;
}

const PICKER_OPERATORS = ['+', '-', '*', '/', '(', ')'];

/**
 * The in-cell editor's keys and the formula cell picker. Owns formula mode
 * (the edit starts with `=`), the picker cell and the editor's input
 * element. The edit text itself belongs to the grid's owner.
 *
 * - Enter commits and starts editing the cell below; Escape cancels the
 *   picker, or else the edit.
 * - Tab and the arrows commit a changed edit (or leave an untouched one
 *   alone) and move on; Tab starts editing the next cell.
 * - In formula mode the arrows move the picker instead, and Enter or an
 *   operator inserts the picked cell's reference.
 */
export function useCellEditor({
  editingCell,
  editValue,
  editStartValue,
  activeSheetIndex,
  rowCount,
  colCount,
  setLocalSelectedCell,
  onCellSelect,
  onCellEdit,
  onCancelEdit,
  onCellDoubleClick,
  onEditValueChange,
}: CellEditorOptions): CellEditor {
  const [isFormulaMode, setIsFormulaMode] = useState(false);
  const [pickerCell, setPickerCell] = useState<CellAddress | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  // Focus and select input when editing starts (but not on every value change)
  useEffect(() => {
    if (editingCell) {
      // Focus after a brief delay to ensure input is rendered
      setTimeout(() => {
        if (inputRef.current) {
          inputRef.current.focus();
          inputRef.current.select();
        }
      }, 0);
    }
  }, [editingCell]);

  // Whether the edit changed the text it started with. Derived on every
  // render, so it never lags behind the editor's value.
  const isModified = editingCell != null && editValue !== editStartValue;

  // Update formula mode when edit value changes
  useEffect(() => {
    setIsFormulaMode(editValue.startsWith('='));
    if (!editValue.startsWith('=')) {
      setPickerCell(null);
    }
  }, [editValue]);

  const insertCellReference = async (col: string, row: number) => {
    const cellRef = getCellAddress(col, row);

    // Check if this cell has a named range
    try {
      const namedRange = await tauriApi.getNamedRangeForCell(activeSheetIndex, cellRef);
      const referenceToInsert = namedRange || cellRef;

      if (onEditValueChange) {
        onEditValueChange(editValue + referenceToInsert);
      }
    } catch (error) {
      // If there's an error, fall back to using the cell address
      console.error('Error checking for named range:', errorMessage(error));
      if (onEditValueChange) {
        onEditValueChange(editValue + cellRef);
      }
    }

    setPickerCell(null);
    // Return focus to input
    setTimeout(() => inputRef.current?.focus(), 0);
  };

  const movePicker = (deltaCol: number, deltaRow: number) => {
    if (!editingCell) return;

    const currentCol = pickerCell?.col || editingCell.col;
    const currentRow = pickerCell?.row || editingCell.row;

    const currentColNum = colLetterToNumber(currentCol);
    const newColNum = Math.max(1, Math.min(colCount, currentColNum + deltaCol));
    const newRow = Math.max(1, Math.min(rowCount, currentRow + deltaRow));

    setPickerCell({
      col: colNumberToLetter(newColNum),
      row: newRow,
    });
  };

  /** Commit a changed edit, or leave an untouched one without writing. */
  const leaveEdit = (col: string, row: number) => {
    if (isModified) {
      onCellEdit?.({ col, row }, editValue);
    } else {
      onCancelEdit?.({ col, row });
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent, col: string, row: number) => {
    // Handle Tab and Shift+Tab for horizontal navigation
    if (e.key === 'Tab') {
      e.preventDefault();

      if (onCellSelect && onCellEdit && onCellDoubleClick) {
        const currentColNum = colLetterToNumber(col);
        const newColNum = e.shiftKey
          ? Math.max(1, currentColNum - 1)
          : Math.min(colCount, currentColNum + 1);
        const newCol = colNumberToLetter(newColNum);

        // A changed edit is committed, an untouched one is left alone;
        // either way Tab moves on and starts editing the next cell.
        leaveEdit(col, row);
        setTimeout(() => onCellDoubleClick({ col: newCol, row }), 50);
      }
      return;
    }

    // Handle arrow keys for unmodified cells or formula mode
    if (
      e.key === 'ArrowUp' ||
      e.key === 'ArrowDown' ||
      e.key === 'ArrowLeft' ||
      e.key === 'ArrowRight'
    ) {
      // In formula mode, arrow keys activate/move the picker and STAY in edit mode
      if (isFormulaMode) {
        e.preventDefault();

        // Move picker (on first press, movePicker will initialize from editingCell)
        switch (e.key) {
          case 'ArrowUp':
            movePicker(0, -1);
            break;
          case 'ArrowDown':
            movePicker(0, 1);
            break;
          case 'ArrowLeft':
            movePicker(-1, 0);
            break;
          case 'ArrowRight':
            movePicker(1, 0);
            break;
        }
        return; // STAY in edit mode - do NOT exit
      }

      // Non-formula mode: arrow keys save the edit and navigate to new cell
      if (onCellSelect && onCellEdit) {
        e.preventDefault();

        const currentColNum = colLetterToNumber(col);
        let newCol = col;
        let newRow = row;

        switch (e.key) {
          case 'ArrowUp':
            newRow = Math.max(1, row - 1);
            break;
          case 'ArrowDown':
            newRow = Math.min(rowCount, row + 1);
            break;
          case 'ArrowLeft':
            newCol = colNumberToLetter(Math.max(1, currentColNum - 1));
            break;
          case 'ArrowRight':
            newCol = colNumberToLetter(Math.min(colCount, currentColNum + 1));
            break;
        }

        // If cell was modified, save the edit; otherwise cancel without saving
        leaveEdit(col, row);

        // Move selection to new cell
        const newAddress = { col: newCol, row: newRow };
        // Optimistically update local state immediately for instant visual feedback
        setLocalSelectedCell(newAddress);
        setTimeout(() => onCellSelect(newAddress), 50);
        return;
      }
    }

    // In formula mode with picker active, math operators insert cell reference + operator
    // Only if picker is active (user has pressed arrow keys)
    if (isFormulaMode && pickerCell && PICKER_OPERATORS.includes(e.key)) {
      e.preventDefault();
      const cellRef = getCellAddress(pickerCell.col, pickerCell.row);

      // Check if this cell has a named range
      tauriApi
        .getNamedRangeForCell(activeSheetIndex, cellRef)
        .then((namedRange) => {
          const referenceToInsert = namedRange || cellRef;
          if (onEditValueChange) {
            onEditValueChange(editValue + referenceToInsert + e.key);
          }
        })
        .catch((error) => {
          // If there's an error, fall back to using the cell address
          console.error('Error checking for named range:', errorMessage(error));
          if (onEditValueChange) {
            onEditValueChange(editValue + cellRef + e.key);
          }
        });

      setPickerCell(null);
      setTimeout(() => inputRef.current?.focus(), 0);
      return;
    }

    if (e.key === 'Enter') {
      // In formula mode with picker active, insert cell reference
      if (isFormulaMode && pickerCell) {
        insertCellReference(pickerCell.col, pickerCell.row);
        e.preventDefault();
        return;
      }

      // Otherwise, save and navigate to next cell
      if (onCellEdit) {
        onCellEdit({ col, row }, editValue);
        // Navigate to next row in same column
        const nextRow = row + 1;
        if (nextRow <= rowCount && onCellDoubleClick) {
          setTimeout(() => onCellDoubleClick({ col, row: nextRow }), 50);
        }
        e.preventDefault();
      }
    } else if (e.key === 'Escape') {
      if (pickerCell) {
        // Cancel picker mode
        setPickerCell(null);
        e.preventDefault();
      } else {
        // Cancel edit: the cell keeps what it held
        onCancelEdit?.({ col, row });
        e.preventDefault();
      }
    }
  };

  const handleInputChange = (value: string) => {
    if (onEditValueChange) {
      onEditValueChange(value);
    }
    // Detect formula mode when user types =
    if (value.startsWith('=') && !isFormulaMode) {
      setIsFormulaMode(true);
    } else if (!value.startsWith('=') && isFormulaMode) {
      setIsFormulaMode(false);
      setPickerCell(null);
    }
  };

  return {
    inputRef,
    pickerCell,
    isPicking: isFormulaMode && editingCell != null && pickerCell !== null,
    insertCellReference,
    handleKeyDown,
    handleInputChange,
  };
}
