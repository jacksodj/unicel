import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useCellName } from './useCellName';
import { answerCommands, commandNames } from '../test/commands';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const B2 = { col: 'B', row: 2 };

beforeEach(() => {
  answerCommands(invoke, {
    get_named_range_for_cell: (args) => (args?.cellAddress === 'B2' ? 'price' : null),
    create_named_range: null,
    rename_named_range: null,
    delete_named_range: null,
  });
});

function renderName() {
  const addToast = vi.fn();
  const refreshDirtyFlag = vi.fn(async () => {});
  const { result } = renderHook(() => useCellName({ addToast, refreshDirtyFlag }));
  return { result, addToast, refreshDirtyFlag };
}

/** Look up B2's name, start editing it and type `text`. */
async function editName(result: ReturnType<typeof renderName>['result'], text: string) {
  await act(() => result.current.lookup(0, 'B2'));
  act(() => result.current.startEditing());
  act(() => result.current.setEditValue(text));
}

describe('useCellName', () => {
  it('looks up a cell’s name on the sheet given', async () => {
    const { result } = renderName();
    await act(() => result.current.lookup(3, 'B2'));
    expect(invoke).toHaveBeenCalledWith('get_named_range_for_cell', {
      sheetIndex: 3,
      cellAddress: 'B2',
    });
    expect(result.current.name).toBe('price');
    await act(() => result.current.lookup(3, 'C1'));
    expect(result.current.name).toBeNull();
  });

  it('starts editing from the current name', async () => {
    const { result } = renderName();
    await editName(result, 'price');
    expect(result.current.isEditing).toBe(true);
    expect(result.current.editValue).toBe('price');
  });

  it('renames in one step', async () => {
    const { result, addToast, refreshDirtyFlag } = renderName();
    await editName(result, '  cost ');
    await act(() => result.current.save(B2, 0));
    expect(invoke).toHaveBeenCalledWith('rename_named_range', {
      oldName: 'price',
      newName: 'cost',
    });
    expect(result.current.name).toBe('cost');
    expect(result.current.isEditing).toBe(false);
    expect(addToast).toHaveBeenCalledWith('Named range saved', 'success');
    expect(refreshDirtyFlag).toHaveBeenCalled();
  });

  it('creates a name for a cell without one, on the sheet given', async () => {
    const { result } = renderName();
    await act(() => result.current.lookup(0, 'C1'));
    act(() => result.current.startEditing());
    act(() => result.current.setEditValue('tax'));
    await act(() => result.current.save({ col: 'C', row: 1 }, 4));
    expect(invoke).toHaveBeenCalledWith('create_named_range', {
      name: 'tax',
      sheetIndex: 4,
      cellAddress: 'C1',
    });
  });

  it('deletes the name when the box is cleared', async () => {
    const { result, addToast } = renderName();
    await editName(result, '');
    await act(() => result.current.save(B2, 0));
    expect(invoke).toHaveBeenCalledWith('delete_named_range', { name: 'price' });
    expect(result.current.name).toBeNull();
    expect(addToast).toHaveBeenCalledWith('Named range deleted', 'success');
  });

  it('sends nothing when the name is unchanged', async () => {
    const { result, refreshDirtyFlag } = renderName();
    await editName(result, 'price');
    await act(() => result.current.save(B2, 0));
    expect(commandNames(invoke)).toEqual(['get_named_range_for_cell']);
    expect(refreshDirtyFlag).not.toHaveBeenCalled();
    expect(result.current.isEditing).toBe(false);
  });

  it('reports a rejected name and keeps the old one', async () => {
    answerCommands(invoke, {
      get_named_range_for_cell: 'price',
      rename_named_range: () => {
        throw { kind: 'invalid_input', message: 'Invalid name: 1x' };
      },
    });
    const { result, addToast } = renderName();
    await editName(result, '1x');
    await act(() => result.current.save(B2, 0));
    expect(addToast).toHaveBeenCalledWith('Failed to save named range: Invalid name: 1x', 'error');
    expect(result.current.name).toBe('price');
  });

  it('cancels and forgets what was typed', async () => {
    const { result } = renderName();
    await editName(result, 'other');
    act(() => result.current.cancel());
    expect(result.current.isEditing).toBe(false);
    expect(result.current.editValue).toBe('');
  });
});
