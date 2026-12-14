// Geometry of the mobile grid: which cells are visible, and which cell is
// under a point. The grid is drawn at a zoom factor and panned by an offset
// (never positive: the top-left corner is cell A1).

import { colNumberToLetter } from '../../lib/address';

/** Column width at zoom 1, in CSS pixels. */
export const CELL_WIDTH = 100;
/** Row height at zoom 1 (Apple's minimum touch target). */
export const CELL_HEIGHT = 44;
/** Width of the row-number column at zoom 1. */
export const ROW_HEADER_WIDTH = 48;

export interface Offset {
  x: number;
  y: number;
}

/** The first visible column and row (0-based) and how many of each to draw. */
export interface VisibleRange {
  startCol: number;
  startRow: number;
  colCount: number;
  rowCount: number;
}

/** The cells to draw for a viewport of `width` x `height` pixels. */
export function visibleRange(
  offset: Offset,
  zoom: number,
  width: number,
  height: number
): VisibleRange {
  const cellWidth = CELL_WIDTH * zoom;
  const cellHeight = CELL_HEIGHT * zoom;
  return {
    startCol: Math.max(0, Math.floor(-offset.x / cellWidth)),
    startRow: Math.max(0, Math.floor(-offset.y / cellHeight)),
    colCount: Math.ceil(width / cellWidth) + 1,
    rowCount: Math.ceil(height / cellHeight) + 1,
  };
}

/**
 * The address of the cell at (`x`, `y`), measured from the grid's top-left
 * corner (headers included), or null over a header.
 */
export function cellAtPoint(x: number, y: number, offset: Offset, zoom: number): string | null {
  const bodyX = x - ROW_HEADER_WIDTH * zoom - offset.x;
  const bodyY = y - CELL_HEIGHT * zoom - offset.y;
  if (x < ROW_HEADER_WIDTH * zoom || y < CELL_HEIGHT * zoom) return null;
  const col = Math.floor(bodyX / (CELL_WIDTH * zoom));
  const row = Math.floor(bodyY / (CELL_HEIGHT * zoom));
  if (col < 0 || row < 0) return null;
  return `${colNumberToLetter(col + 1)}${row + 1}`;
}
