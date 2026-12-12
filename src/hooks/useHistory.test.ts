import { beforeEach, describe, expect, it, vi } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { NO_HISTORY, useHistory } from './useHistory';
import { answerCommands, commandNames } from '../test/commands';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const STATE = { can_undo: true, can_redo: false, undo_label: 'Edit A1', redo_label: null };

beforeEach(() => {
  answerCommands(invoke, { get_history_state: STATE, undo: 'Edit A1', redo: 'Edit B2' });
});

describe('useHistory', () => {
  it('starts with nothing to undo and mirrors the backend when refreshed', async () => {
    const { result } = renderHook(() => useHistory(vi.fn()));
    expect(result.current.historyState).toEqual(NO_HISTORY);
    await act(() => result.current.refreshHistory());
    expect(result.current.historyState).toEqual(STATE);
  });

  it('falls back to nothing to undo when the state cannot be read', async () => {
    answerCommands(invoke, {
      get_history_state: () => {
        throw { kind: 'no_workbook', message: 'No workbook loaded' };
      },
    });
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { result } = renderHook(() => useHistory(vi.fn()));
    await act(() => result.current.refreshHistory());
    expect(result.current.historyState).toEqual(NO_HISTORY);
  });

  it('undoes, shows the result, then names the step', async () => {
    const addToast = vi.fn();
    const order: string[] = [];
    const { result } = renderHook(() => useHistory(addToast));
    await act(() =>
      result.current.step('undo', async () => {
        order.push(`applied after ${commandNames(invoke).join(',')}`);
      })
    );
    expect(order).toEqual(['applied after undo']);
    expect(addToast).toHaveBeenCalledWith('Undid Edit A1', 'success');

    await act(() => result.current.step('redo', async () => {}));
    expect(addToast).toHaveBeenLastCalledWith('Redid Edit B2', 'success');
  });

  it('reports a failed step and re-reads the history', async () => {
    answerCommands(invoke, {
      get_history_state: STATE,
      undo: () => {
        throw { kind: 'invalid_input', message: 'Nothing to undo' };
      },
    });
    const addToast = vi.fn();
    const applyStep = vi.fn();
    const { result } = renderHook(() => useHistory(addToast));
    await act(() => result.current.step('undo', applyStep));
    expect(applyStep).not.toHaveBeenCalled();
    expect(addToast).toHaveBeenCalledWith('Failed to undo: Nothing to undo', 'error');
    expect(commandNames(invoke)).toEqual(['undo', 'get_history_state']);
  });

  it('bumps the layout version', () => {
    const { result } = renderHook(() => useHistory(vi.fn()));
    act(() => result.current.bumpLayoutVersion());
    act(() => result.current.bumpLayoutVersion());
    expect(result.current.layoutVersion).toBe(2);
  });
});
