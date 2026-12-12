import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useCellEditor, type CellEditorOptions } from './useCellEditor';
import { answerCommands } from '../test/commands';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  answerCommands(invoke, {
    get_named_range_for_cell: (args) => (args?.cellAddress === 'B1' ? 'price' : null),
  });
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

const B2 = { col: 'B', row: 2 };

/** A key event as the editor's onKeyDown receives it. */
function keyEvent(key: string, shiftKey = false) {
  return { key, shiftKey, preventDefault: vi.fn() } as unknown as React.KeyboardEvent & {
    preventDefault: ReturnType<typeof vi.fn>;
  };
}

function renderEditor(options: Partial<CellEditorOptions> = {}) {
  const props: CellEditorOptions = {
    editingCell: B2,
    editValue: '5 m',
    editStartValue: '5 m',
    activeSheetIndex: 1,
    rowCount: 10,
    colCount: 5,
    setLocalSelectedCell: vi.fn(),
    onCellSelect: vi.fn(),
    onCellEdit: vi.fn(),
    onCancelEdit: vi.fn(),
    onCellDoubleClick: vi.fn(),
    onEditValueChange: vi.fn(),
    ...options,
  };
  const hook = renderHook((p: CellEditorOptions) => useCellEditor(p), { initialProps: props });
  return { ...hook, props };
}

describe('useCellEditor', () => {
  it('commits on Enter and starts editing the cell below', () => {
    const { result, props } = renderEditor({ editValue: '7 m' });
    const e = keyEvent('Enter');
    act(() => result.current.handleKeyDown(e, 'B', 2));
    expect(props.onCellEdit).toHaveBeenCalledWith(B2, '7 m');
    expect(e.preventDefault).toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(50));
    expect(props.onCellDoubleClick).toHaveBeenCalledWith({ col: 'B', row: 3 });
  });

  it('cancels on Escape', () => {
    const { result, props } = renderEditor();
    act(() => result.current.handleKeyDown(keyEvent('Escape'), 'B', 2));
    expect(props.onCancelEdit).toHaveBeenCalledWith(B2);
    expect(props.onCellEdit).not.toHaveBeenCalled();
  });

  it('leaves an untouched edit with an arrow without writing, and moves', () => {
    const { result, props } = renderEditor();
    act(() => result.current.handleKeyDown(keyEvent('ArrowLeft'), 'B', 2));
    expect(props.onCancelEdit).toHaveBeenCalledWith(B2);
    expect(props.onCellEdit).not.toHaveBeenCalled();
    expect(props.setLocalSelectedCell).toHaveBeenCalledWith({ col: 'A', row: 2 });
    act(() => vi.advanceTimersByTime(50));
    expect(props.onCellSelect).toHaveBeenCalledWith({ col: 'A', row: 2 });
  });

  it('commits a changed edit on Shift+Tab and edits the cell to the left', () => {
    const { result, props } = renderEditor({ editValue: '9 m' });
    act(() => result.current.handleKeyDown(keyEvent('Tab', true), 'B', 2));
    expect(props.onCellEdit).toHaveBeenCalledWith(B2, '9 m');
    act(() => vi.advanceTimersByTime(50));
    expect(props.onCellDoubleClick).toHaveBeenCalledWith({ col: 'A', row: 2 });
  });

  it('in a formula, moves the picker with the arrows and inserts the picked cell’s name', async () => {
    const { result, props } = renderEditor({ editValue: '=', editStartValue: '' });
    expect(result.current.isPicking).toBe(false);
    act(() => result.current.handleKeyDown(keyEvent('ArrowUp'), 'B', 2));
    expect(result.current.pickerCell).toEqual({ col: 'B', row: 1 });
    expect(result.current.isPicking).toBe(true);
    expect(props.onCancelEdit).not.toHaveBeenCalled();

    await act(async () => result.current.handleKeyDown(keyEvent('Enter'), 'B', 2));
    expect(invoke).toHaveBeenCalledWith('get_named_range_for_cell', {
      sheetIndex: 1,
      cellAddress: 'B1',
    });
    expect(props.onEditValueChange).toHaveBeenCalledWith('=price');
    expect(result.current.pickerCell).toBeNull();
    expect(props.onCellEdit).not.toHaveBeenCalled();
  });

  it('inserts the picked cell and the operator typed', async () => {
    const { result, props } = renderEditor({ editValue: '=', editStartValue: '' });
    act(() => result.current.handleKeyDown(keyEvent('ArrowRight'), 'B', 2));
    await act(async () => result.current.handleKeyDown(keyEvent('*'), 'B', 2));
    expect(props.onEditValueChange).toHaveBeenCalledWith('=C2*');
  });

  it('leaves formula mode when the text no longer starts with =', () => {
    const { result, props } = renderEditor({ editValue: '=', editStartValue: '' });
    act(() => result.current.handleKeyDown(keyEvent('ArrowDown'), 'B', 2));
    act(() => result.current.handleInputChange('x'));
    expect(props.onEditValueChange).toHaveBeenCalledWith('x');
    expect(result.current.pickerCell).toBeNull();
  });
});
