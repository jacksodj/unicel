import { useEffect, useRef, useState, type MutableRefObject, type RefObject } from 'react';
import type { CellAddress } from '../types/workbook';

export interface GridSelection {
  /**
   * The selected cell as the grid shows it. It follows `selectedCell`, and
   * moves at once when the grid moves the selection itself, before the
   * owner of the selection has answered.
   */
  localSelectedCell: CellAddress | null;
  /** Move the shown selection ahead of the owner (optimistic). */
  setLocalSelectedCell: (address: CellAddress | null) => void;
  /** The latest `selectedCell`, for listeners that must not go stale. */
  selectedCellRef: MutableRefObject<CellAddress | null | undefined>;
}

/**
 * The grid's view of the selection, and keeping the selected cell in view
 * and focused. Owns the optimistic local copy of the selection; the
 * selection itself belongs to the grid's owner (`selectedCell`).
 *
 * - Scrolls the selected cell into view when `selectedCell` changes.
 * - Roving focus: while keyboard focus is in the grid (or was lost when the
 *   cell editor closed), keeps it on the selected cell, so the grid stays
 *   reachable with Tab and screen readers follow the selection.
 */
export function useGridSelection(
  selectedCell: CellAddress | null | undefined,
  editingCell: CellAddress | null | undefined,
  gridContainerRef: RefObject<HTMLElement>
): GridSelection {
  const [localSelectedCell, setLocalSelectedCell] = useState<CellAddress | null>(
    selectedCell || null
  );
  const selectedCellRef = useRef<CellAddress | null | undefined>(selectedCell);

  // Keep ref and local state in sync with prop
  useEffect(() => {
    selectedCellRef.current = selectedCell;
    setLocalSelectedCell(selectedCell || null);
  }, [selectedCell]);

  // Auto-scroll to keep selected cell visible
  useEffect(() => {
    if (!selectedCell || !gridContainerRef.current) return;

    const cellElement = gridContainerRef.current.querySelector(
      `[data-cell="${selectedCell.col}${selectedCell.row}"]`
    );

    if (cellElement) {
      cellElement.scrollIntoView({
        behavior: 'smooth',
        block: 'nearest', // Only scroll vertically if needed
        inline: 'nearest', // Only scroll horizontally if needed
      });
    }
  }, [selectedCell, gridContainerRef]);

  // Roving focus (see above)
  useEffect(() => {
    const container = gridContainerRef.current;
    if (!container || editingCell || !localSelectedCell) return;
    const active = document.activeElement;
    const focusInGrid = active !== null && container.contains(active);
    const focusLost = active === null || active === document.body;
    if (!focusInGrid && !focusLost) return;
    const cellElement = container.querySelector<HTMLElement>(
      `[data-cell="${localSelectedCell.col}${localSelectedCell.row}"]`
    );
    if (cellElement && cellElement !== active) {
      cellElement.focus({ preventScroll: true });
    }
  }, [localSelectedCell, editingCell, gridContainerRef]);

  return { localSelectedCell, setLocalSelectedCell, selectedCellRef };
}
