import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useStructureEdits } from './useStructureEdits';
import { answerCommands } from '../test/commands';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  answerCommands(invoke, {
    insert_column_before: null,
    insert_column_after: null,
    insert_row_before: null,
    insert_row_after: null,
    delete_column: null,
    delete_row: null,
  });
});

function renderEdits() {
  const reload = vi.fn(async () => null);
  const addToast = vi.fn();
  const overlay = { show: vi.fn(), hide: vi.fn() };
  const { result } = renderHook(() =>
    useStructureEdits({ activeSheetIndex: 3, reload, addToast, overlay })
  );
  return { result, reload, addToast, overlay };
}

describe('useStructureEdits', () => {
  it.each([
    [
      'insertColumnBefore',
      'C',
      'insert_column_before',
      { col: 'C', sheetIndex: 3 },
      'Column inserted before C',
      'Inserting column...',
    ],
    [
      'insertColumnAfter',
      'C',
      'insert_column_after',
      { col: 'C', sheetIndex: 3 },
      'Column inserted after C',
      'Inserting column...',
    ],
    [
      'insertRowBefore',
      4,
      'insert_row_before',
      { row: 4, sheetIndex: 3 },
      'Row inserted before 4',
      'Inserting row...',
    ],
    [
      'insertRowAfter',
      4,
      'insert_row_after',
      { row: 4, sheetIndex: 3 },
      'Row inserted after 4',
      'Inserting row...',
    ],
  ] as const)('%s on the sheet shown', async (method, target, command, args, toast, loading) => {
    const { result, reload, addToast, overlay } = renderEdits();
    await act(() => (result.current[method] as (t: string | number) => Promise<void>)(target));
    expect(overlay.show).toHaveBeenCalledWith(loading);
    expect(invoke).toHaveBeenCalledWith(command, args);
    expect(reload).toHaveBeenCalledWith(3);
    expect(addToast).toHaveBeenCalledWith(toast, 'success');
    expect(overlay.hide).toHaveBeenCalled();
  });

  it('reports a failed insert and still hides the overlay', async () => {
    answerCommands(invoke, {
      insert_row_after: () => {
        throw { kind: 'invalid_input', message: 'Invalid row or column edit: row 0' };
      },
    });
    const { result, reload, addToast, overlay } = renderEdits();
    await act(() => result.current.insertRowAfter(0));
    expect(addToast).toHaveBeenCalledWith(
      'Failed to insert row: Invalid row or column edit: row 0',
      'error'
    );
    expect(reload).not.toHaveBeenCalled();
    expect(overlay.hide).toHaveBeenCalled();
  });

  it('deletes a column only once it is confirmed', async () => {
    const { result, reload, addToast } = renderEdits();
    act(() => result.current.requestDeleteColumn('B'));
    expect(result.current.pendingDelete).toEqual({ type: 'column', identifier: 'B' });
    expect(invoke).not.toHaveBeenCalled();

    await act(() => result.current.confirmDelete());
    expect(invoke).toHaveBeenCalledWith('delete_column', { col: 'B', sheetIndex: 3 });
    expect(addToast).toHaveBeenCalledWith('Column B deleted', 'success');
    expect(reload).toHaveBeenCalledWith(3);
    expect(result.current.pendingDelete).toBeNull();
  });

  it('deletes a row once confirmed, and forgets a cancelled one', async () => {
    const { result } = renderEdits();
    act(() => result.current.requestDeleteRow(7));
    act(() => result.current.cancelDelete());
    expect(result.current.pendingDelete).toBeNull();
    await act(() => result.current.confirmDelete());
    expect(invoke).not.toHaveBeenCalled();

    act(() => result.current.requestDeleteRow(7));
    await act(() => result.current.confirmDelete());
    expect(invoke).toHaveBeenCalledWith('delete_row', { row: 7, sheetIndex: 3 });
  });
});
