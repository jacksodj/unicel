import { describe, expect, it, vi } from 'vitest';
import { fireEvent, renderHook } from '@testing-library/react';
import { useGridKeyboard, type GridKeyboardOptions } from './useGridKeyboard';
import type { CellAddress } from '../types/workbook';

function renderKeyboard(selected: CellAddress | null, options: Partial<GridKeyboardOptions> = {}) {
  const props: GridKeyboardOptions = {
    selectedCellRef: { current: selected },
    editingCell: null,
    editorRef: { current: null },
    rowCount: 3,
    colCount: 2,
    setLocalSelectedCell: vi.fn(),
    onCellSelect: vi.fn(),
    onCellDoubleClick: vi.fn(),
    onEditValueChange: vi.fn(),
    ...options,
  };
  renderHook(() => useGridKeyboard(props));
  return props;
}

describe('useGridKeyboard', () => {
  it('moves the selection with the arrows and stops at the edges', () => {
    const props = renderKeyboard({ col: 'B', row: 3 });
    fireEvent.keyDown(document, { key: 'ArrowRight' });
    fireEvent.keyDown(document, { key: 'ArrowDown' });
    fireEvent.keyDown(document, { key: 'ArrowUp' });
    expect(props.onCellSelect).toHaveBeenNthCalledWith(1, { col: 'B', row: 3 });
    expect(props.onCellSelect).toHaveBeenNthCalledWith(2, { col: 'B', row: 3 });
    expect(props.onCellSelect).toHaveBeenNthCalledWith(3, { col: 'B', row: 2 });
    expect(props.setLocalSelectedCell).toHaveBeenLastCalledWith({ col: 'B', row: 2 });
  });

  it('starts an edit on Enter, F2 or a printable key', () => {
    vi.useFakeTimers();
    try {
      const props = renderKeyboard({ col: 'A', row: 1 });
      fireEvent.keyDown(document, { key: 'Enter' });
      fireEvent.keyDown(document, { key: 'F2' });
      fireEvent.keyDown(document, { key: 'q' });
      fireEvent.keyDown(document, { key: 'q', ctrlKey: true });
      expect(props.onCellDoubleClick).toHaveBeenCalledTimes(3);
      vi.runAllTimers();
      expect(props.onEditValueChange).toHaveBeenCalledWith('q');
    } finally {
      vi.useRealTimers();
    }
  });

  it('does nothing while editing or with nothing selected', () => {
    const editing = renderKeyboard({ col: 'A', row: 1 }, { editingCell: { col: 'A', row: 1 } });
    const none = renderKeyboard(null);
    fireEvent.keyDown(document, { key: 'ArrowDown' });
    fireEvent.keyDown(document, { key: 'Enter' });
    for (const props of [editing, none]) {
      expect(props.onCellSelect).not.toHaveBeenCalled();
      expect(props.onCellDoubleClick).not.toHaveBeenCalled();
    }
  });
});
