import { describe, expect, it } from 'vitest';
import {
  CELL_HEIGHT,
  CELL_WIDTH,
  ROW_HEADER_WIDTH,
  cellAtPoint,
  visibleRange,
} from './gridGeometry';

describe('the mobile grid geometry', () => {
  it('finds the cell under a point, past the headers', () => {
    const origin = { x: 0, y: 0 };
    expect(cellAtPoint(ROW_HEADER_WIDTH + 1, CELL_HEIGHT + 1, origin, 1)).toBe('A1');
    expect(cellAtPoint(ROW_HEADER_WIDTH + CELL_WIDTH + 1, CELL_HEIGHT * 3 + 1, origin, 1)).toBe(
      'B3'
    );
    // Over a header there is no cell.
    expect(cellAtPoint(10, CELL_HEIGHT + 1, origin, 1)).toBeNull();
    expect(cellAtPoint(ROW_HEADER_WIDTH + 1, 10, origin, 1)).toBeNull();
  });

  it('follows panning and zoom', () => {
    // Panned one column and two rows: the first cell shown is B3.
    const panned = { x: -CELL_WIDTH, y: -2 * CELL_HEIGHT };
    expect(cellAtPoint(ROW_HEADER_WIDTH + 1, CELL_HEIGHT + 1, panned, 1)).toBe('B3');
    // At zoom 2 everything is twice the size.
    expect(cellAtPoint(2 * ROW_HEADER_WIDTH + 1, 2 * CELL_HEIGHT + 1, { x: 0, y: 0 }, 2)).toBe(
      'A1'
    );
    expect(
      cellAtPoint(2 * ROW_HEADER_WIDTH + 2 * CELL_WIDTH + 1, 2 * CELL_HEIGHT + 1, { x: 0, y: 0 }, 2)
    ).toBe('B1');
  });

  it('draws enough cells to fill the viewport from the first visible one', () => {
    expect(visibleRange({ x: 0, y: 0 }, 1, 1000, 880)).toEqual({
      startCol: 0,
      startRow: 0,
      colCount: 11,
      rowCount: 21,
    });
    expect(visibleRange({ x: -250, y: -100 }, 1, 1000, 880)).toMatchObject({
      startCol: 2,
      startRow: 2,
    });
    // Zoomed out, more cells fit.
    expect(visibleRange({ x: 0, y: 0 }, 0.5, 1000, 880).colCount).toBe(21);
  });
});
