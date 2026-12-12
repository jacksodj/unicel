import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, fireEvent, renderHook } from '@testing-library/react';
import { useGridSizing, type GridSizingOptions } from './useGridSizing';
import { answerCommands, commandNames } from '../test/commands';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  answerCommands(invoke, {
    get_all_column_widths: { B: 140 },
    get_all_row_heights: { 3: 40 },
    set_column_width: null,
    set_row_height: null,
  });
});

const mouse = (clientX: number, clientY: number) => ({
  clientX,
  clientY,
  preventDefault: vi.fn(),
  stopPropagation: vi.fn(),
});

async function renderSizing(options: Partial<GridSizingOptions> = {}) {
  const hook = renderHook((props: GridSizingOptions) => useGridSizing(props), {
    initialProps: { activeSheetIndex: 1, cellCount: 2, layoutVersion: 0, ...options },
  });
  await act(async () => {});
  return hook;
}

describe('useGridSizing', () => {
  it('reads the sizes of the sheet shown, with defaults for the rest', async () => {
    const { result } = await renderSizing();
    expect(invoke).toHaveBeenCalledWith('get_all_column_widths', { sheetIndex: 1 });
    expect(invoke).toHaveBeenCalledWith('get_all_row_heights', { sheetIndex: 1 });
    expect(result.current.columnWidth('B')).toBe(140);
    expect(result.current.columnWidth('A')).toBe(100);
    expect(result.current.rowHeight(3)).toBe(40);
    expect(result.current.rowHeight(1)).toBe(25);
  });

  it('waits for cells before the first read, unless the layout changed', async () => {
    const { rerender } = await renderSizing({ cellCount: 0 });
    expect(commandNames(invoke)).toEqual([]);
    rerender({ activeSheetIndex: 1, cellCount: 0, layoutVersion: 1 });
    await act(async () => {});
    expect(commandNames(invoke)).toEqual(['get_all_column_widths', 'get_all_row_heights']);
  });

  it('follows a column drag, keeps a minimum width, and saves on release', async () => {
    const onLayoutChange = vi.fn();
    const { result } = await renderSizing({ onLayoutChange });
    const start = mouse(500, 0);
    act(() => result.current.startColumnResize('B', start));
    expect(start.preventDefault).toHaveBeenCalled();
    expect(start.stopPropagation).toHaveBeenCalled();

    act(() => {
      fireEvent.mouseMove(document, { clientX: 530, clientY: 0 });
    });
    expect(result.current.columnWidth('B')).toBe(170);
    act(() => {
      fireEvent.mouseMove(document, { clientX: 300, clientY: 0 });
    });
    expect(result.current.columnWidth('B')).toBe(50);

    await act(async () => {
      fireEvent.mouseUp(document);
    });
    expect(invoke).toHaveBeenCalledWith('set_column_width', { col: 'B', width: 50, sheetIndex: 1 });
    expect(onLayoutChange).toHaveBeenCalledTimes(1);
  });

  it('follows a row drag and saves it', async () => {
    const { result } = await renderSizing();
    act(() => result.current.startRowResize(3, mouse(0, 100)));
    act(() => {
      fireEvent.mouseMove(document, { clientX: 0, clientY: 110 });
    });
    await act(async () => {
      fireEvent.mouseUp(document);
    });
    expect(invoke).toHaveBeenCalledWith('set_row_height', { row: 3, height: 50, sheetIndex: 1 });
  });
});
