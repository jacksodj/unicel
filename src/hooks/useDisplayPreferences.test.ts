import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useDisplayPreferences } from './useDisplayPreferences';
import { answerCommands } from '../test/commands';
import type { DisplayMode } from '../types/workbook';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  answerCommands(invoke, { set_display_mode: null });
});

function renderPreferences() {
  const order: string[] = [];
  const view = {
    displayMode: 'AsEntered' as DisplayMode,
    showDisplayMode: vi.fn((mode: DisplayMode) => order.push(`show ${mode}`)),
    activeSheetIndex: 1,
    reload: vi.fn(async () => {
      order.push('reload');
      return null;
    }),
    refreshDirtyFlag: vi.fn(async () => {}),
  };
  invoke.mockImplementation(async (command: string) => {
    order.push(command);
    return null;
  });
  const addToast = vi.fn();
  const { result } = renderHook(() => useDisplayPreferences({ view, addToast }));
  return { result, view, addToast, order };
}

describe('useDisplayPreferences', () => {
  it('shows the mode at once, stores it, then reloads the sheet shown', async () => {
    const { result, view, addToast, order } = renderPreferences();
    await act(() => result.current.changeDisplayMode('Metric'));
    expect(order).toEqual(['show Metric', 'set_display_mode', 'reload']);
    expect(invoke).toHaveBeenCalledWith('set_display_mode', { mode: 'Metric' });
    expect(view.reload).toHaveBeenCalledWith(1);
    expect(addToast).toHaveBeenCalledWith('Display mode changed to Metric', 'success');
  });

  it('opens and closes the preferences dialog, re-reading the dirty flag on close', () => {
    const { result, view } = renderPreferences();
    act(() => result.current.openPreferences());
    expect(result.current.isPreferencesOpen).toBe(true);
    act(() => result.current.closePreferences());
    expect(result.current.isPreferencesOpen).toBe(false);
    expect(view.refreshDirtyFlag).toHaveBeenCalled();
  });

  it('reloads the sheet shown when the preferences are saved', async () => {
    const { result, view, addToast } = renderPreferences();
    await act(() => result.current.preferencesSaved());
    expect(view.reload).toHaveBeenCalledWith(1);
    expect(addToast).toHaveBeenCalledWith('Unit preferences saved', 'success');
  });
});
