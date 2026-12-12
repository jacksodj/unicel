import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useSelectionAndEditing } from './useSelectionAndEditing';
import { answerCommands, commandNames } from '../test/commands';
import type { Cell } from '../types/workbook';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const CELLS = new Map<string, Cell>([
  [
    'A1',
    {
      value: { type: 'number', value: 10 },
      storageUnit: 'm',
      displayUnit: 'ft',
      displayText: '32.8 ft',
      editText: '10 m',
    },
  ],
]);

beforeEach(() => {
  answerCommands(invoke, { set_cell: null });
});

function renderEditing(activeSheetIndex = 2) {
  const reload = vi.fn(async () => null);
  const addToast = vi.fn();
  const { result } = renderHook(() =>
    useSelectionAndEditing({ cells: CELLS, activeSheetIndex, reload, addToast })
  );
  return { result, reload, addToast };
}

const A1 = { col: 'A', row: 1 };

describe('useSelectionAndEditing', () => {
  it('selects without editing and shows the edit text and unit', () => {
    const { result } = renderEditing();
    act(() => result.current.select(A1));
    expect(result.current.selectedCell).toEqual(A1);
    expect(result.current.editingCell).toBeNull();
    expect(result.current.editValue).toBe('10 m');
    expect(result.current.selectedCellUnit).toBe('m');
  });

  it('commits an edit started in the cell keeping its unit, then reloads', async () => {
    const { result, reload } = renderEditing();
    act(() => result.current.startEdit(A1));
    expect(result.current).toMatchObject({
      editingCell: A1,
      editValue: '10 m',
      editStartValue: '10 m',
    });
    await act(() => result.current.commit(A1, '12'));
    expect(invoke).toHaveBeenCalledWith('set_cell', {
      address: 'A1',
      value: '12',
      sheetIndex: 2,
      keepUnit: true,
    });
    expect(reload).toHaveBeenCalledWith(2);
    expect(result.current.editingCell).toBeNull();
    expect(result.current.selectedCell).toEqual(A1);
  });

  it('commits the formula bar as typed for a cell selected without editing', async () => {
    const { result } = renderEditing();
    act(() => result.current.select(A1));
    act(() => result.current.setEditValue('12'));
    await act(async () => result.current.commitFormulaBar());
    expect(invoke).toHaveBeenCalledWith('set_cell', {
      address: 'A1',
      value: '12',
      sheetIndex: 2,
      keepUnit: false,
    });
  });

  it('does nothing from the formula bar with no cell selected', async () => {
    const { result } = renderEditing();
    await act(async () => result.current.commitFormulaBar());
    expect(commandNames(invoke)).toEqual([]);
  });

  it('cancels without writing', () => {
    const { result } = renderEditing();
    act(() => result.current.startEdit(A1));
    act(() => result.current.cancel(A1));
    expect(result.current.editingCell).toBeNull();
    expect(result.current.selectedCell).toEqual(A1);
    expect(commandNames(invoke)).toEqual([]);
  });

  it('reports a rejected edit and closes the editor', async () => {
    answerCommands(invoke, {
      set_cell: () => {
        throw { kind: 'invalid_input', message: 'Unknown unit: furlongz' };
      },
    });
    const { result, reload, addToast } = renderEditing();
    act(() => result.current.startEdit(A1));
    await act(() => result.current.commit(A1, '3 furlongz'));
    expect(addToast).toHaveBeenCalledWith('Failed to set cell: Unknown unit: furlongz', 'error');
    expect(reload).not.toHaveBeenCalled();
    expect(result.current.editingCell).toBeNull();
  });

  it('shows the selected cell’s text from freshly loaded cells', () => {
    const { result } = renderEditing();
    act(() => result.current.select(A1));
    const fresh = new Map(CELLS);
    fresh.set('A1', { ...CELLS.get('A1')!, editText: '20 m' });
    act(() => result.current.showSelectedCellText(fresh));
    expect(result.current.editValue).toBe('20 m');
  });
});
