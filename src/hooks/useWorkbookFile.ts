import { useCallback, useEffect, useState } from 'react';
import { tauriApi, type LoadWarning } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';
import type { LoadingOverlay } from './useLoadingOverlay';
import type { WorkbookView } from './useWorkbookView';

export interface WorkbookFileOptions {
  /** The parts of the workbook view that file operations reload or reset. */
  view: Pick<
    WorkbookView,
    | 'isDirty'
    | 'activeSheetIndex'
    | 'reload'
    | 'refreshDirtyFlag'
    | 'setDirty'
    | 'clearCells'
    | 'showNewWorkbookSheets'
  >;
  addToast: AddToast;
  overlay: Pick<LoadingOverlay, 'show' | 'hide'>;
  /** Called when New has replaced the workbook (to clear the selection). */
  onNewWorkbook: () => void;
}

export interface WorkbookFile {
  /** The workbook's name, for the title bar. */
  workbookName: string;
  /** What the last open could not read as written; empty when dismissed. */
  loadWarnings: LoadWarning[];
  dismissLoadWarnings: () => void;
  newWorkbook: () => Promise<void>;
  open: () => Promise<void>;
  openRecent: (path: string) => Promise<void>;
  save: () => Promise<void>;
  saveAs: () => Promise<void>;
  exportExcel: () => Promise<void>;
  /** Copy the debug report of the sheet shown to the clipboard. */
  exportDebugInfo: () => Promise<void>;
  isExamplePickerOpen: boolean;
  openExamplePicker: () => void;
  closeExamplePicker: () => void;
  openExample: (filename: string) => Promise<void>;
}

interface OpenLabels {
  loading: string;
  success: string;
  withWarnings: string;
  failure: string;
}

const WORKBOOK_LABELS: OpenLabels = {
  loading: 'Opening workbook...',
  success: 'Workbook loaded successfully',
  withWarnings: 'Workbook loaded',
  failure: 'Failed to open workbook',
};

const EXAMPLE_LABELS: OpenLabels = {
  loading: 'Opening example...',
  success: 'Example loaded successfully',
  withWarnings: 'Example loaded',
  failure: 'Failed to open example',
};

/**
 * The workbook as a file: creating one on start-up and on New, opening
 * (from a dialog, the recent list or the examples), saving, Save As and
 * the Excel and debug exports. Owns the workbook's name, the load warnings
 * of the last open and whether the example picker is open. The dirty flag
 * stays the backend's; this re-reads it through the view.
 */
export function useWorkbookFile({
  view,
  addToast,
  overlay,
  onNewWorkbook,
}: WorkbookFileOptions): WorkbookFile {
  const [workbookName, setWorkbookName] = useState('Untitled');
  const [loadWarnings, setLoadWarnings] = useState<LoadWarning[]>([]);
  const [isExamplePickerOpen, setIsExamplePickerOpen] = useState(false);
  const { reload } = view;

  // Initialize workbook on mount
  useEffect(() => {
    const initWorkbook = async () => {
      try {
        await tauriApi.createWorkbook('Untitled');
        await reload();
        addToast('Workbook initialized', 'success');
      } catch (error) {
        addToast(`Failed to initialize: ${errorMessage(error)}`, 'error');
      }
    };
    initWorkbook();
  }, [addToast, reload]);

  const dismissLoadWarnings = useCallback(() => setLoadWarnings([]), []);

  const newWorkbook = async () => {
    if (view.isDirty && !confirm('You have unsaved changes. Create new workbook?')) {
      return;
    }

    try {
      overlay.show('Creating new workbook...');
      await tauriApi.createWorkbook('Untitled');
      view.clearCells();
      onNewWorkbook();
      await view.refreshDirtyFlag();
      setWorkbookName('Untitled');
      view.showNewWorkbookSheets();
      addToast('New workbook created', 'success');
    } catch (error) {
      addToast(`Failed to create workbook: ${errorMessage(error)}`, 'error');
    } finally {
      overlay.hide();
    }
  };

  /**
   * Load a workbook file, reload the grid, and show what the load could not
   * read (if anything).
   */
  const openWorkbookAt = async (path: string, labels: OpenLabels) => {
    try {
      overlay.show(labels.loading);
      await tauriApi.loadWorkbook(path);
      await view.reload();

      const info = await tauriApi.getWorkbookInfo();
      setWorkbookName(info.name);
      view.setDirty(info.is_dirty);

      let warnings: LoadWarning[] = [];
      try {
        warnings = await tauriApi.getLoadWarnings();
      } catch (error) {
        console.error('Failed to read load warnings:', errorMessage(error));
      }
      setLoadWarnings(warnings);
      if (warnings.length > 0) {
        const count = `${warnings.length} warning${warnings.length === 1 ? '' : 's'}`;
        addToast(`${labels.withWarnings} with ${count}`, 'warning');
      } else {
        addToast(labels.success, 'success');
      }
    } catch (error) {
      addToast(`${labels.failure}: ${errorMessage(error)}`, 'error');
    } finally {
      overlay.hide();
    }
  };

  const open = async () => {
    let filePath: string | null;
    try {
      filePath = await tauriApi.openFileDialog();
    } catch (error) {
      addToast(`Failed to open workbook: ${errorMessage(error)}`, 'error');
      return;
    }
    if (!filePath) return;
    await openWorkbookAt(filePath, WORKBOOK_LABELS);
  };

  const openRecent = async (path: string) => {
    await openWorkbookAt(path, WORKBOOK_LABELS);
  };

  const saveAs = async () => {
    try {
      const filePath = await tauriApi.saveFileDialog();
      if (!filePath) return;

      overlay.show('Saving workbook...');
      await tauriApi.saveWorkbook(filePath);
      await view.refreshDirtyFlag();

      addToast('Workbook saved successfully', 'success');
    } catch (error) {
      addToast(`Failed to save workbook: ${errorMessage(error)}`, 'error');
    } finally {
      overlay.hide();
    }
  };

  const save = async () => {
    try {
      overlay.show('Saving workbook...');

      // Check if we have a current file
      const currentFile = await tauriApi.getCurrentFile();
      if (currentFile) {
        await tauriApi.saveWorkbook(currentFile);
        await view.refreshDirtyFlag();
        addToast('Workbook saved successfully', 'success');
      } else {
        // No current file, do Save As
        await saveAs();
      }
    } catch (error) {
      addToast(`Failed to save workbook: ${errorMessage(error)}`, 'error');
    } finally {
      overlay.hide();
    }
  };

  const exportExcel = async () => {
    try {
      // Default to the workbook's file with .xlsx, or its name
      const currentFile = await tauriApi.getCurrentFile();
      const defaultPath = currentFile
        ? currentFile.replace(/\.usheet(\.json)?$/, '.xlsx')
        : `${workbookName}.xlsx`;

      const filePath = await tauriApi.saveExcelFileDialog(defaultPath);
      if (!filePath) return;

      overlay.show('Exporting to Excel...');
      await tauriApi.exportToExcel(filePath);
      addToast('Workbook exported to Excel successfully', 'success');
    } catch (error) {
      addToast(`Failed to export to Excel: ${errorMessage(error)}`, 'error');
    } finally {
      overlay.hide();
    }
  };

  const exportDebugInfo = async () => {
    try {
      await tauriApi.exportDebugToClipboard(view.activeSheetIndex);
      addToast('Debug info copied to clipboard', 'success');
    } catch (error) {
      addToast(`Failed to export debug info: ${errorMessage(error)}`, 'error');
    }
  };

  const openExample = async (filename: string) => {
    let examplePath: string;
    try {
      examplePath = await tauriApi.getExampleWorkbookPath(filename);
    } catch (error) {
      addToast(`Failed to open example: ${errorMessage(error)}`, 'error');
      return;
    }
    await openWorkbookAt(examplePath, EXAMPLE_LABELS);
  };

  return {
    workbookName,
    loadWarnings,
    dismissLoadWarnings,
    newWorkbook,
    open,
    openRecent,
    save,
    saveAs,
    exportExcel,
    exportDebugInfo,
    isExamplePickerOpen,
    openExamplePicker: () => setIsExamplePickerOpen(true),
    closeExamplePicker: () => setIsExamplePickerOpen(false),
    openExample,
  };
}
