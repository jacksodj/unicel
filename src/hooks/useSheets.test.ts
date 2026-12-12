import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useSheets } from './useSheets';
import { answerCommands, commandNames } from '../test/commands';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  answerCommands(invoke, {
    set_active_sheet: null,
    add_sheet: 2,
    rename_sheet: null,
    sheet_has_data: false,
    delete_sheet: null,
  });
});

afterEach(() => {
  vi.restoreAllMocks();
});

function renderSheets(sheetNames = ['One', 'Two', 'Three'], activeSheetIndex = 0) {
  const reload = vi.fn(async () => null);
  const addToast = vi.fn();
  const onSheetChanged = vi.fn();
  const { result } = renderHook(() =>
    useSheets({ view: { sheetNames, activeSheetIndex, reload }, addToast, onSheetChanged })
  );
  return { result, reload, addToast, onSheetChanged };
}

describe('useSheets', () => {
  it('switches sheet, reloads it and clears the selection', async () => {
    const { result, reload, onSheetChanged } = renderSheets();
    await act(() => result.current.change(1));
    expect(invoke).toHaveBeenCalledWith('set_active_sheet', { index: 1 });
    expect(reload).toHaveBeenCalledWith(1);
    expect(onSheetChanged).toHaveBeenCalled();
  });

  it('cycles forwards and backwards, wrapping around', async () => {
    const { result } = renderSheets(['One', 'Two', 'Three'], 0);
    await act(async () => result.current.cycle(-1));
    expect(invoke).toHaveBeenLastCalledWith('set_active_sheet', { index: 2 });
    await act(async () => result.current.cycle(1));
    expect(invoke).toHaveBeenLastCalledWith('set_active_sheet', { index: 1 });
  });

  it('does not cycle with one sheet', async () => {
    const { result } = renderSheets(['Only']);
    await act(async () => result.current.cycle(1));
    expect(commandNames(invoke)).toEqual([]);
  });

  it('adds a sheet and shows it', async () => {
    const { result, reload, addToast } = renderSheets();
    await act(() => result.current.add());
    expect(commandNames(invoke)).toEqual(['add_sheet', 'set_active_sheet']);
    expect(invoke).toHaveBeenLastCalledWith('set_active_sheet', { index: 2 });
    expect(reload).toHaveBeenCalledWith(2);
    expect(addToast).toHaveBeenCalledWith('New sheet created', 'success');
  });

  it('renames with the trimmed text', async () => {
    const { result, reload } = renderSheets(['One', 'Two'], 1);
    act(() => result.current.startRename(0, 'One'));
    expect(result.current.renamingIndex).toBe(0);
    expect(result.current.renameValue).toBe('One');
    act(() => result.current.setRenameValue('  First  '));
    await act(() => result.current.commitRename());
    expect(invoke).toHaveBeenCalledWith('rename_sheet', { index: 0, newName: 'First' });
    expect(reload).toHaveBeenCalledWith(1);
    expect(result.current.renamingIndex).toBeNull();
  });

  it('treats an empty name as cancelling the rename', async () => {
    const { result } = renderSheets();
    act(() => result.current.startRename(0, 'One'));
    act(() => result.current.setRenameValue('   '));
    await act(() => result.current.commitRename());
    expect(commandNames(invoke)).toEqual([]);
    expect(result.current.renamingIndex).toBeNull();
  });

  it('deletes a sheet without data without asking', async () => {
    const confirm = vi.spyOn(window, 'confirm');
    const { result, reload, addToast } = renderSheets();
    await act(() => result.current.remove(1, 'Two'));
    expect(confirm).not.toHaveBeenCalled();
    expect(invoke).toHaveBeenCalledWith('delete_sheet', { index: 1 });
    expect(reload).toHaveBeenCalledWith();
    expect(addToast).toHaveBeenCalledWith('Sheet deleted successfully', 'success');
  });

  it('asks before deleting a sheet with data, and keeps it on No', async () => {
    answerCommands(invoke, { sheet_has_data: true, delete_sheet: null });
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const { result } = renderSheets();
    await act(() => result.current.remove(1, 'Two'));
    expect(confirm).toHaveBeenCalledWith(
      'Are you sure you want to delete sheet "Two"? You can undo this with Undo.'
    );
    expect(commandNames(invoke)).not.toContain('delete_sheet');
  });

  it('shows the backend’s error for the last sheet', async () => {
    answerCommands(invoke, {
      sheet_has_data: false,
      delete_sheet: () => {
        throw { kind: 'invalid_input', message: 'Cannot remove the last sheet' };
      },
    });
    const { result, addToast } = renderSheets(['Only']);
    await act(() => result.current.remove(0, 'Only'));
    expect(addToast).toHaveBeenCalledWith(
      'Failed to delete sheet: Cannot remove the last sheet',
      'error'
    );
  });
});
