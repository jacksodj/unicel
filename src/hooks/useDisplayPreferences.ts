import { useState } from 'react';
import type { DisplayMode } from '../types/workbook';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';
import type { WorkbookView } from './useWorkbookView';

export interface DisplayPreferencesOptions {
  /** The display mode shown, and the reloads that apply a change. */
  view: Pick<
    WorkbookView,
    'displayMode' | 'showDisplayMode' | 'activeSheetIndex' | 'reload' | 'refreshDirtyFlag'
  >;
  addToast: AddToast;
  /**
   * The toast once the preferences dialog applied its changes; "Unit
   * preferences saved" unless given (the iOS viewer cannot save them).
   */
  preferencesSavedMessage?: string;
}

export interface DisplayPreferences {
  displayMode: DisplayMode;
  /** Switch As Entered / Metric / Imperial; stored with the workbook. */
  changeDisplayMode: (mode: DisplayMode) => Promise<void>;
  isPreferencesOpen: boolean;
  openPreferences: () => void;
  /** The preferences dialog closed (saved or not). */
  closePreferences: () => void;
  /** The preferences dialog saved; show the cells in the new units. */
  preferencesSaved: () => Promise<void>;
}

/**
 * How values are displayed: the display mode toggle and the unit
 * preferences dialog. Owns whether the dialog is open; the mode and the
 * preferences themselves are the workbook's (the backend's).
 */
export function useDisplayPreferences({
  view,
  addToast,
  preferencesSavedMessage = 'Unit preferences saved',
}: DisplayPreferencesOptions): DisplayPreferences {
  const [isPreferencesOpen, setIsPreferencesOpen] = useState(false);

  const changeDisplayMode = async (mode: DisplayMode) => {
    try {
      view.showDisplayMode(mode);
      await tauriApi.setDisplayMode(mode);
      await view.reload(view.activeSheetIndex); // Reload cells with new display mode
      addToast(`Display mode changed to ${mode}`, 'success');
    } catch (error) {
      addToast(`Failed to change display mode: ${errorMessage(error)}`, 'error');
    }
  };

  const closePreferences = () => {
    setIsPreferencesOpen(false);
    // Choosing CGS or MKS applies at once, and Cancel restores what the
    // dialog opened with: both are steps in the history.
    view.refreshDirtyFlag();
  };

  const preferencesSaved = async () => {
    // Reload cells to apply new preferences
    await view.reload(view.activeSheetIndex);
    addToast(preferencesSavedMessage, 'success');
  };

  return {
    displayMode: view.displayMode,
    changeDisplayMode,
    isPreferencesOpen,
    openPreferences: () => setIsPreferencesOpen(true),
    closePreferences,
    preferencesSaved,
  };
}
