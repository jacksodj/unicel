import { useCallback, useState } from 'react';
import { tauriApi, type HistoryState } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';

/** Nothing to undo or redo: the state before the backend has answered. */
export const NO_HISTORY: HistoryState = {
  can_undo: false,
  can_redo: false,
  undo_label: null,
  redo_label: null,
};

export type HistoryDirection = 'undo' | 'redo';

export interface History {
  /** What Undo and Redo would do, as the backend last said. */
  historyState: HistoryState;
  /** Re-read the history state from the backend. Stable across renders. */
  refreshHistory: () => Promise<void>;
  /**
   * Changes after every undo or redo, so the grid re-reads column widths
   * and row heights, which a step can change without changing the cells.
   */
  layoutVersion: number;
  /** Mark the sizes as possibly changed (bumps `layoutVersion`). */
  bumpLayoutVersion: () => void;
  /**
   * Undo or redo one step, then run `applyStep` to show its result, then
   * say what was undone or redone. On failure, report it and re-read the
   * history state.
   */
  step: (direction: HistoryDirection, applyStep: () => Promise<void>) => Promise<void>;
}

/**
 * The undo history as the frontend knows it: a mirror of the backend's
 * (`get_history_state`), the undo and redo commands, and the layout version
 * that tells the grid to re-read sizes after a step.
 */
export function useHistory(addToast: AddToast): History {
  // Mirrors the backend's undo history (get_history_state); re-read wherever
  // the dirty flag is.
  const [historyState, setHistoryState] = useState<HistoryState>(NO_HISTORY);
  const [layoutVersion, setLayoutVersion] = useState(0);

  const refreshHistory = useCallback(async () => {
    try {
      setHistoryState(await tauriApi.getHistoryState());
    } catch (error) {
      console.error('Failed to read the undo history:', errorMessage(error));
      setHistoryState(NO_HISTORY);
    }
  }, []);

  const bumpLayoutVersion = useCallback(() => setLayoutVersion((version) => version + 1), []);

  const step = async (direction: HistoryDirection, applyStep: () => Promise<void>) => {
    try {
      const label = direction === 'undo' ? await tauriApi.undo() : await tauriApi.redo();
      await applyStep();
      addToast(`${direction === 'undo' ? 'Undid' : 'Redid'} ${label}`, 'success');
    } catch (error) {
      addToast(`Failed to ${direction}: ${errorMessage(error)}`, 'error');
      await refreshHistory();
    }
  };

  return { historyState, refreshHistory, layoutVersion, bumpLayoutVersion, step };
}
