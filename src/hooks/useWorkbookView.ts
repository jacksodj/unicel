import { useCallback, useState } from 'react';
import type { Cell, DisplayMode } from '../types/workbook';
import { tauriApi } from '../api/tauri';
import { toCell } from '../api/cells';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';

/** The sheet a reload showed and its cells. */
export interface ShownSheet {
  index: number;
  cells: Map<string, Cell>;
}

export interface WorkbookView {
  /** The cells of the sheet shown, by A1 address. */
  cells: Map<string, Cell>;
  sheetNames: string[];
  /** The sheet shown; commands that act on cells are given it. */
  activeSheetIndex: number;
  /** The backend's unsaved-changes flag. */
  isDirty: boolean;
  /** The display mode saved with the workbook. */
  displayMode: DisplayMode;
  /**
   * Reload the cells of a sheet, the sheet names, the dirty flag, the
   * display mode and the undo history. With no sheet (after Open, an undo
   * or deleting a sheet) the sheet shown is the one the backend made
   * active. Resolves to the sheet shown and its cells, or null if reading
   * them failed (which it reports). Never rejects. Stable across renders.
   */
  reload: (sheetIndex?: number) => Promise<ShownSheet | null>;
  /**
   * Re-read the backend's unsaved-changes flag and undo history after a
   * change that does not reload cells. Stable across renders.
   */
  refreshDirtyFlag: () => Promise<void>;
  /** Take the dirty flag from a `WorkbookInfo` read elsewhere. */
  setDirty: (isDirty: boolean) => void;
  /** Show the display mode at once, before the backend has applied it. */
  showDisplayMode: (mode: DisplayMode) => void;
  /** Show no cells (a new, empty workbook). */
  clearCells: () => void;
  /** Show the one sheet a new workbook has. */
  showNewWorkbookSheets: () => void;
}

/**
 * What the frontend shows of the open workbook, mirrored from the backend:
 * the shown sheet's cells, the sheet list and which sheet is shown, the
 * unsaved-changes flag and the display mode. They are read together by
 * `reload`, which also asks `refreshHistory` to re-read the undo history.
 * Nothing here decides anything; the backend does.
 */
export function useWorkbookView(
  addToast: AddToast,
  refreshHistory: () => Promise<void>
): WorkbookView {
  const [cells, setCells] = useState<Map<string, Cell>>(createMockCells);
  const [sheetNames, setSheetNames] = useState<string[]>(['Sheet1']);
  const [activeSheetIndex, setActiveSheetIndex] = useState(0);
  // Mirrors the backend's dirty flag (WorkbookInfo.is_dirty); only ever set from it.
  const [isDirty, setIsDirty] = useState(false);
  const [displayMode, setDisplayMode] = useState<DisplayMode>('AsEntered');

  const reload = useCallback(
    async (sheetIndex?: number): Promise<ShownSheet | null> => {
      void refreshHistory();
      try {
        const [workbookInfo, mode] = await Promise.all([
          tauriApi.getWorkbookInfo(),
          tauriApi.getDisplayMode(),
        ]);
        const index = sheetIndex ?? workbookInfo.active_sheet_index;
        const cellsData = await tauriApi.getSheetCells(index);

        const newCells = new Map<string, Cell>();
        for (const [address, cellData] of cellsData) {
          newCells.set(address, toCell(cellData));
        }

        setCells(newCells);
        setSheetNames(workbookInfo.sheet_names);
        setActiveSheetIndex(index);
        setIsDirty(workbookInfo.is_dirty);
        // The display mode is saved with the workbook; follow the open file.
        setDisplayMode(mode);
        return { index, cells: newCells };
      } catch (error) {
        addToast(`Failed to load cells: ${errorMessage(error)}`, 'error');
        return null;
      }
    },
    [addToast, refreshHistory]
  );

  const refreshDirtyFlag = useCallback(async () => {
    void refreshHistory();
    try {
      const info = await tauriApi.getWorkbookInfo();
      setIsDirty(info.is_dirty);
    } catch (error) {
      console.error('Failed to read workbook state:', errorMessage(error));
    }
  }, [refreshHistory]);

  return {
    cells,
    sheetNames,
    activeSheetIndex,
    isDirty,
    displayMode,
    reload,
    refreshDirtyFlag,
    setDirty: setIsDirty,
    showDisplayMode: setDisplayMode,
    clearCells: () => setCells(new Map()),
    showNewWorkbookSheets: () => {
      setSheetNames(['Sheet1']);
      setActiveSheetIndex(0);
    },
  };
}

/**
 * What the grid shows before the backend has answered on start-up; the
 * first reload replaces it.
 */
function createMockCells(): Map<string, Cell> {
  const cells = new Map<string, Cell>();

  cells.set('A1', {
    value: { type: 'number', value: 100 },
    storageUnit: 'm',
    displayUnit: 'm',
    displayText: '100 m',
    editText: '100 m',
  });

  cells.set('A2', {
    value: { type: 'number', value: 200 },
    storageUnit: 'm',
    displayUnit: 'm',
    displayText: '200 m',
    editText: '200 m',
  });

  cells.set('A3', {
    value: { type: 'number', value: 300 },
    storageUnit: 'm',
    formula: '=A1 + A2',
    displayText: '300 m',
    editText: '=A1 + A2',
  });

  cells.set('B1', {
    value: { type: 'number', value: 3.28084 },
    storageUnit: 'm',
    displayUnit: 'ft',
    displayText: '3.28084 ft',
    editText: '1 m',
  });

  cells.set('C1', {
    value: { type: 'number', value: 50 },
    storageUnit: 'USD',
    displayText: '50.00 USD',
    editText: '50 USD',
  });

  cells.set('C2', {
    value: { type: 'number', value: 100 },
    storageUnit: 'USD',
    warning: 'Unit mismatch in formula',
    displayText: '100.00 USD',
    editText: '100 USD',
  });

  return cells;
}
