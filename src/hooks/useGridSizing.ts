import { useEffect, useState } from 'react';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';

export const DEFAULT_COLUMN_WIDTH = 100;
export const DEFAULT_ROW_HEIGHT = 25;
const MIN_COLUMN_WIDTH = 50;
const MIN_ROW_HEIGHT = 20;

interface ResizeState {
  type: 'column' | 'row';
  target: string | number;
  startPos: number;
  startSize: number;
}

/** The parts of a mouse event a resize starts from. */
export type ResizeStartEvent = Pick<
  React.MouseEvent,
  'clientX' | 'clientY' | 'preventDefault' | 'stopPropagation'
>;

export interface GridSizingOptions {
  /** The sheet shown; sizes are read from and saved to it. */
  activeSheetIndex: number;
  /** How many cells the sheet holds; sizes are first read once it has any. */
  cellCount: number;
  /** Changes when the sizes may have changed in the backend (undo, redo). */
  layoutVersion: number;
  /** Called after a dragged width or height has been saved. */
  onLayoutChange?: () => void;
}

export interface GridSizing {
  /** The width of a column in pixels. */
  columnWidth: (col: string) => number;
  /** The height of a row in pixels. */
  rowHeight: (row: number) => number;
  /** Start dragging a column's right edge. */
  startColumnResize: (col: string, event: ResizeStartEvent) => void;
  /** Start dragging a row's bottom edge. */
  startRowResize: (row: number, event: ResizeStartEvent) => void;
}

/**
 * Column widths and row heights of the sheet the grid shows. Owns the sizes:
 * reads them from the backend (once the sheet has cells, and again whenever
 * `layoutVersion` changes), follows a drag on a header edge, and saves the
 * new size to the backend when the mouse is released.
 */
export function useGridSizing({
  activeSheetIndex,
  cellCount,
  layoutVersion,
  onLayoutChange,
}: GridSizingOptions): GridSizing {
  const [columnWidths, setColumnWidths] = useState<Record<string, number>>({});
  const [rowHeights, setRowHeights] = useState<Record<number, number>>({});
  const [resizeState, setResizeState] = useState<ResizeState | null>(null);

  // Load stored column widths and row heights
  useEffect(() => {
    // Only load dimensions after cells are loaded (indicates sheet is ready),
    // or when told they changed
    if (cellCount === 0 && layoutVersion === 0) return;

    const loadDimensions = async () => {
      try {
        const widths = await tauriApi.getAllColumnWidths(activeSheetIndex);
        const heights = await tauriApi.getAllRowHeights(activeSheetIndex);
        setColumnWidths(widths);
        setRowHeights(heights);
      } catch (error) {
        console.error('Error loading dimensions:', errorMessage(error));
      }
    };
    loadDimensions();
  }, [activeSheetIndex, cellCount, layoutVersion]);

  // Follow the mouse during a resize; save the size when it is released.
  useEffect(() => {
    if (!resizeState) return;

    const handleMouseMove = (e: MouseEvent) => {
      if (resizeState.type === 'column') {
        const delta = e.clientX - resizeState.startPos;
        const newWidth = Math.max(MIN_COLUMN_WIDTH, resizeState.startSize + delta);
        setColumnWidths((prev) => ({
          ...prev,
          [resizeState.target]: newWidth,
        }));
      } else {
        const delta = e.clientY - resizeState.startPos;
        const newHeight = Math.max(MIN_ROW_HEIGHT, resizeState.startSize + delta);
        setRowHeights((prev) => ({
          ...prev,
          [resizeState.target]: newHeight,
        }));
      }
    };

    const handleMouseUp = async () => {
      if (resizeState.type === 'column') {
        const width = columnWidths[resizeState.target as string] || DEFAULT_COLUMN_WIDTH;
        try {
          await tauriApi.setColumnWidth(resizeState.target as string, width, activeSheetIndex);
        } catch (error) {
          console.error('Error saving column width:', errorMessage(error));
        }
      } else {
        const height = rowHeights[resizeState.target as number] || DEFAULT_ROW_HEIGHT;
        try {
          await tauriApi.setRowHeight(resizeState.target as number, height, activeSheetIndex);
        } catch (error) {
          console.error('Error saving row height:', errorMessage(error));
        }
      }
      setResizeState(null);
      onLayoutChange?.();
    };

    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', handleMouseUp);

    return () => {
      document.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseup', handleMouseUp);
    };
  }, [resizeState, columnWidths, rowHeights, onLayoutChange, activeSheetIndex]);

  const columnWidth = (col: string) => columnWidths[col] || DEFAULT_COLUMN_WIDTH;
  const rowHeight = (row: number) => rowHeights[row] || DEFAULT_ROW_HEIGHT;

  const startColumnResize = (col: string, e: ResizeStartEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setResizeState({
      type: 'column',
      target: col,
      startPos: e.clientX,
      startSize: columnWidth(col),
    });
  };

  const startRowResize = (row: number, e: ResizeStartEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setResizeState({
      type: 'row',
      target: row,
      startPos: e.clientY,
      startSize: rowHeight(row),
    });
  };

  return { columnWidth, rowHeight, startColumnResize, startRowResize };
}
