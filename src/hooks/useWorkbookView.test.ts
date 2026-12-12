import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useWorkbookView } from './useWorkbookView';
import { answerCommands } from '../test/commands';
import type { CellData } from '../api/dtos';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const CELL: CellData = {
  value: { type: 'Number', value: 5 },
  storage_unit: 'm',
  display_unit: null,
  formula: null,
  warning: null,
  display_text: '5 m',
  edit_text: '5 m',
};

beforeEach(() => {
  answerCommands(invoke, {
    get_workbook_info: {
      name: 'Book',
      sheet_names: ['One', 'Two'],
      active_sheet_index: 1,
      is_dirty: true,
    },
    get_display_mode: 'Metric',
    get_sheet_cells: [['B2', CELL]],
  });
});

function renderView() {
  const addToast = vi.fn();
  const refreshHistory = vi.fn(async () => {});
  const { result } = renderHook(() => useWorkbookView(addToast, refreshHistory));
  return { result, addToast, refreshHistory };
}

describe('useWorkbookView', () => {
  it('reloads the backend’s active sheet when given none', async () => {
    const { result, refreshHistory } = renderView();
    let shown: Awaited<ReturnType<typeof result.current.reload>> = null;
    await act(async () => {
      shown = await result.current.reload();
    });

    expect(refreshHistory).toHaveBeenCalled();
    expect(invoke).toHaveBeenCalledWith('get_sheet_cells', { sheetIndex: 1 });
    expect(shown).toMatchObject({ index: 1 });
    expect(result.current).toMatchObject({
      sheetNames: ['One', 'Two'],
      activeSheetIndex: 1,
      isDirty: true,
      displayMode: 'Metric',
    });
    expect([...result.current.cells.keys()]).toEqual(['B2']);
    expect(result.current.cells.get('B2')).toMatchObject({ displayText: '5 m', storageUnit: 'm' });
  });

  it('reloads the sheet it is given', async () => {
    const { result } = renderView();
    await act(() => result.current.reload(0));
    expect(invoke).toHaveBeenCalledWith('get_sheet_cells', { sheetIndex: 0 });
    expect(result.current.activeSheetIndex).toBe(0);
  });

  it('reports a failed reload and resolves to null', async () => {
    answerCommands(invoke, {
      get_workbook_info: () => {
        throw { kind: 'internal', message: 'lock poisoned' };
      },
      get_display_mode: 'AsEntered',
    });
    const { result, addToast } = renderView();
    let shown: unknown = 'not called';
    await act(async () => {
      shown = await result.current.reload();
    });
    expect(shown).toBeNull();
    expect(addToast).toHaveBeenCalledWith('Failed to load cells: lock poisoned', 'error');
  });

  it('refreshes only the dirty flag (and the history)', async () => {
    const { result, refreshHistory } = renderView();
    await act(() => result.current.refreshDirtyFlag());
    expect(result.current.isDirty).toBe(true);
    expect(refreshHistory).toHaveBeenCalled();
    expect(invoke).not.toHaveBeenCalledWith('get_sheet_cells', expect.anything());
  });

  it('keeps reload and refreshDirtyFlag stable across renders', () => {
    // The start-up effect depends on `reload`; a new one would re-run it.
    const addToast = vi.fn();
    const refreshHistory = vi.fn(async () => {});
    const { result, rerender } = renderHook(() => useWorkbookView(addToast, refreshHistory));
    const { reload, refreshDirtyFlag } = result.current;
    rerender();
    expect(result.current.reload).toBe(reload);
    expect(result.current.refreshDirtyFlag).toBe(refreshDirtyFlag);
  });

  it('shows a new workbook and an optimistic display mode', () => {
    const { result } = renderView();
    act(() => {
      result.current.clearCells();
      result.current.showNewWorkbookSheets();
      result.current.showDisplayMode('Imperial');
      result.current.setDirty(true);
    });
    expect(result.current.cells.size).toBe(0);
    expect(result.current).toMatchObject({
      sheetNames: ['Sheet1'],
      activeSheetIndex: 0,
      displayMode: 'Imperial',
      isDirty: true,
    });
  });
});
