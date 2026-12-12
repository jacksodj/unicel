import { describe, expect, it, vi } from 'vitest';
import { fireEvent, renderHook } from '@testing-library/react';
import { useAppShortcuts, type AppShortcuts } from './useAppShortcuts';
import { NO_HISTORY } from './useHistory';

function shortcuts(overrides: Partial<AppShortcuts> = {}): AppShortcuts {
  return {
    selectedCell: null,
    editingCell: null,
    historyState: { ...NO_HISTORY, can_undo: true, can_redo: true },
    undo: vi.fn(),
    redo: vi.fn(),
    cycleSheet: vi.fn(),
    save: vi.fn(),
    saveAs: vi.fn(),
    open: vi.fn(),
    newWorkbook: vi.fn(),
    clearCell: vi.fn(),
    ...overrides,
  };
}

const key = (init: KeyboardEventInit, target: Element | Document = document) =>
  fireEvent.keyDown(target, init);

describe('useAppShortcuts', () => {
  it('maps the file and sheet shortcuts', () => {
    const s = shortcuts();
    renderHook(() => useAppShortcuts(s));
    key({ key: 's', ctrlKey: true });
    key({ key: 'S', ctrlKey: true, shiftKey: true });
    key({ key: 'o', metaKey: true });
    key({ key: 'n', ctrlKey: true });
    key({ key: 'Tab', ctrlKey: true });
    key({ key: 'Tab', ctrlKey: true, shiftKey: true });
    expect(s.save).toHaveBeenCalledTimes(1);
    expect(s.saveAs).toHaveBeenCalledTimes(1);
    expect(s.open).toHaveBeenCalledTimes(1);
    expect(s.newWorkbook).toHaveBeenCalledTimes(1);
    expect(s.cycleSheet).toHaveBeenNthCalledWith(1, 1);
    expect(s.cycleSheet).toHaveBeenNthCalledWith(2, -1);
  });

  it('undoes and redoes only when the history allows it', () => {
    const s = shortcuts({ historyState: { ...NO_HISTORY, can_undo: true } });
    renderHook(() => useAppShortcuts(s));
    key({ key: 'z', ctrlKey: true });
    key({ key: 'y', ctrlKey: true });
    key({ key: 'Z', ctrlKey: true, shiftKey: true });
    expect(s.undo).toHaveBeenCalledTimes(1);
    expect(s.redo).not.toHaveBeenCalled();
  });

  it('uses the latest shortcuts without re-subscribing', () => {
    const first = shortcuts({ historyState: NO_HISTORY });
    const second = shortcuts();
    const add = vi.spyOn(document, 'addEventListener');
    const { rerender } = renderHook((s: AppShortcuts) => useAppShortcuts(s), {
      initialProps: first,
    });
    rerender(second);
    key({ key: 'z', ctrlKey: true });
    expect(first.undo).not.toHaveBeenCalled();
    expect(second.undo).toHaveBeenCalledTimes(1);
    expect(add.mock.calls.filter(([type]) => type === 'keydown')).toHaveLength(1);
    add.mockRestore();
  });

  it('clears the selected cell on Delete or Backspace, but not while editing', () => {
    const cell = { col: 'B', row: 2 };
    const s = shortcuts({ selectedCell: cell });
    const { rerender } = renderHook((props: AppShortcuts) => useAppShortcuts(props), {
      initialProps: s,
    });
    key({ key: 'Delete' });
    key({ key: 'Backspace' });
    expect(s.clearCell).toHaveBeenCalledTimes(2);
    expect(s.clearCell).toHaveBeenCalledWith(cell);

    const editing = shortcuts({ selectedCell: cell, editingCell: cell });
    rerender(editing);
    key({ key: 'Delete' });
    key({ key: 'z', ctrlKey: true });
    expect(editing.clearCell).not.toHaveBeenCalled();
    expect(editing.undo).not.toHaveBeenCalled();
  });

  it('leaves undo and Backspace to a text field', () => {
    const s = shortcuts({ selectedCell: { col: 'A', row: 1 } });
    renderHook(() => useAppShortcuts(s));
    const field = document.createElement('input');
    document.body.appendChild(field);
    key({ key: 'z', ctrlKey: true }, field);
    key({ key: 'Backspace' }, field);
    expect(s.undo).not.toHaveBeenCalled();
    expect(s.clearCell).not.toHaveBeenCalled();
    field.remove();
  });
});
