import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook, waitFor } from '@testing-library/react';
import { useWorkbookFile } from './useWorkbookFile';
import { answerCommands, commandNames } from '../test/commands';
import type { LoadWarning } from '../api/dtos';

const invoke = vi.hoisted(() => vi.fn());
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

let currentFile: string | null;
let loadWarnings: LoadWarning[];

beforeEach(() => {
  currentFile = null;
  loadWarnings = [];
  dialog.open.mockReset();
  dialog.save.mockReset();
  answerCommands(invoke, {
    create_workbook: null,
    load_workbook: null,
    save_workbook: null,
    export_to_excel: null,
    export_debug_to_clipboard: null,
    get_current_file: () => currentFile,
    get_load_warnings: () => loadWarnings,
    get_workbook_info: {
      name: 'Budget',
      sheet_names: ['S'],
      active_sheet_index: 0,
      is_dirty: false,
    },
    get_example_workbook_path: (args) => `/examples/${String(args?.filename)}`,
  });
});

afterEach(() => {
  vi.restoreAllMocks();
});

async function renderFile(isDirty = false) {
  const order: string[] = [];
  const view = {
    isDirty,
    activeSheetIndex: 2,
    reload: vi.fn(async () => {
      order.push('reload');
      return null;
    }),
    refreshDirtyFlag: vi.fn(async () => {
      order.push('refreshDirtyFlag');
    }),
    setDirty: vi.fn(),
    clearCells: vi.fn(() => order.push('clearCells')),
    showNewWorkbookSheets: vi.fn(() => order.push('showNewWorkbookSheets')),
  };
  const addToast = vi.fn();
  const overlay = { show: vi.fn(), hide: vi.fn() };
  const onNewWorkbook = vi.fn(() => order.push('onNewWorkbook'));
  const hook = renderHook(() => useWorkbookFile({ view, addToast, overlay, onNewWorkbook }));
  // Start-up creates a workbook and reloads.
  await waitFor(() => expect(addToast).toHaveBeenCalledWith('Workbook initialized', 'success'));
  invoke.mockClear();
  addToast.mockClear();
  order.length = 0;
  return { ...hook, view, addToast, overlay, order };
}

describe('useWorkbookFile', () => {
  it('creates an untitled workbook on start-up, once', async () => {
    const { rerender } = await renderFile();
    rerender();
    await act(async () => {});
    expect(commandNames(invoke)).toEqual([]);
  });

  it('opens a file, takes its name and lists what it could not read', async () => {
    loadWarnings = [{ sheet: 'S', cell: 'A1', message: 'kept as text' }];
    dialog.open.mockResolvedValue('/work/budget.usheet');
    const { result, view, addToast } = await renderFile();
    await act(() => result.current.open());
    expect(invoke).toHaveBeenCalledWith('load_workbook', { path: '/work/budget.usheet' });
    expect(view.reload).toHaveBeenCalledWith();
    expect(view.setDirty).toHaveBeenCalledWith(false);
    expect(result.current.workbookName).toBe('Budget');
    expect(result.current.loadWarnings).toEqual(loadWarnings);
    expect(addToast).toHaveBeenCalledWith('Workbook loaded with 1 warning', 'warning');
    act(() => result.current.dismissLoadWarnings());
    expect(result.current.loadWarnings).toEqual([]);
  });

  it('does nothing when the open dialog is cancelled', async () => {
    dialog.open.mockResolvedValue(null);
    const { result } = await renderFile();
    await act(() => result.current.open());
    expect(commandNames(invoke)).toEqual([]);
  });

  it('opens an example with its own wording', async () => {
    const { result, addToast, overlay } = await renderFile();
    act(() => result.current.openExamplePicker());
    expect(result.current.isExamplePickerOpen).toBe(true);
    await act(() => result.current.openExample('tutorial.usheet'));
    expect(overlay.show).toHaveBeenCalledWith('Opening example...');
    expect(invoke).toHaveBeenCalledWith('load_workbook', { path: '/examples/tutorial.usheet' });
    expect(addToast).toHaveBeenCalledWith('Example loaded successfully', 'success');
  });

  it('saves to the current file', async () => {
    currentFile = '/work/book.usheet';
    const { result, view, addToast } = await renderFile();
    await act(() => result.current.save());
    expect(invoke).toHaveBeenCalledWith('save_workbook', { path: '/work/book.usheet' });
    expect(view.refreshDirtyFlag).toHaveBeenCalled();
    expect(addToast).toHaveBeenCalledWith('Workbook saved successfully', 'success');
    expect(dialog.save).not.toHaveBeenCalled();
  });

  it('asks where to save when there is no current file', async () => {
    dialog.save.mockResolvedValue('/work/new.usheet');
    const { result } = await renderFile();
    await act(() => result.current.save());
    expect(dialog.save).toHaveBeenCalled();
    expect(commandNames(invoke)).toEqual(['get_current_file', 'save_workbook']);
    expect(invoke).toHaveBeenLastCalledWith('save_workbook', { path: '/work/new.usheet' });
  });

  it('exports to Excel next to the current file', async () => {
    currentFile = '/work/book.usheet';
    dialog.save.mockResolvedValue('/work/book.xlsx');
    const { result, addToast } = await renderFile();
    await act(() => result.current.exportExcel());
    expect(dialog.save).toHaveBeenCalledWith(
      expect.objectContaining({ defaultPath: '/work/book.xlsx' })
    );
    expect(invoke).toHaveBeenLastCalledWith('export_to_excel', { path: '/work/book.xlsx' });
    expect(addToast).toHaveBeenCalledWith('Workbook exported to Excel successfully', 'success');
  });

  it('copies the debug report of the sheet shown', async () => {
    const { result } = await renderFile();
    await act(() => result.current.exportDebugInfo());
    expect(invoke).toHaveBeenCalledWith(
      'export_debug_to_clipboard',
      expect.objectContaining({ sheetIndex: 2 })
    );
  });

  it('asks before replacing unsaved changes with a new workbook', async () => {
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false);
    const { result } = await renderFile(true);
    await act(() => result.current.newWorkbook());
    expect(confirm).toHaveBeenCalledWith('You have unsaved changes. Create new workbook?');
    expect(commandNames(invoke)).toEqual([]);
  });

  it('creates a new workbook and resets what is shown, in order', async () => {
    const { result, order, addToast } = await renderFile();
    await act(() => result.current.newWorkbook());
    expect(invoke).toHaveBeenCalledWith('create_workbook', { name: 'Untitled' });
    expect(order).toEqual([
      'clearCells',
      'onNewWorkbook',
      'refreshDirtyFlag',
      'showNewWorkbookSheets',
    ]);
    expect(result.current.workbookName).toBe('Untitled');
    expect(addToast).toHaveBeenCalledWith('New workbook created', 'success');
  });
});
