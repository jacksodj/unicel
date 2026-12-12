import { useState, useEffect, useCallback, useRef } from 'react';
import Grid from './Grid';
import Ribbon from './Ribbon';
import StatusBar from './StatusBar';
import { ToastContainer } from './Toast';
import { LoadingOverlay } from './LoadingSpinner';
import UnitPreferencesDialog from './UnitPreferencesDialog';
import ExamplePickerDialog from './ExamplePickerDialog';
import NamedRangesDialog from './NamedRangesDialog';
import { DeleteConfirmDialog } from './DeleteConfirmDialog';
import LoadWarningsDialog from './LoadWarningsDialog';
import type { Cell, CellAddress, DisplayMode } from '../types/workbook';
import { getCellAddress } from '../lib/address';
import { isKeyForAnotherControl } from '../lib/keyboard';
import { tauriApi, HistoryState, LoadWarning } from '../api/tauri';
import { toCell } from '../api/cells';
import { errorMessage } from '../api/errors';

/** Nothing to undo or redo: the state before the backend has answered. */
const NO_HISTORY: HistoryState = {
  can_undo: false,
  can_redo: false,
  undo_label: null,
  redo_label: null,
};

interface ToastMessage {
  id: string;
  message: string;
  type?: 'info' | 'success' | 'warning' | 'error';
}

// Mock data for testing
function createMockCells(): Map<string, Cell> {
  const cells = new Map<string, Cell>();

  // Add some test data
  cells.set('A1', {
    value: { type: 'number', value: 100 },
    storageUnit: 'm',
    displayUnit: 'm',
    displayText: '100 m',
    editText: '100 m',
  });

  cells.set('A2', {
    value: { type: 'number', value: 200 },
    storageUnit: 'm',
    displayUnit: 'm',
    displayText: '200 m',
    editText: '200 m',
  });

  cells.set('A3', {
    value: { type: 'number', value: 300 },
    storageUnit: 'm',
    formula: '=A1 + A2',
    displayText: '300 m',
    editText: '=A1 + A2',
  });

  cells.set('B1', {
    value: { type: 'number', value: 3.28084 },
    storageUnit: 'm',
    displayUnit: 'ft',
    displayText: '3.28084 ft',
    editText: '1 m',
  });

  cells.set('C1', {
    value: { type: 'number', value: 50 },
    storageUnit: 'USD',
    displayText: '50.00 USD',
    editText: '50 USD',
  });

  cells.set('C2', {
    value: { type: 'number', value: 100 },
    storageUnit: 'USD',
    warning: 'Unit mismatch in formula',
    displayText: '100.00 USD',
    editText: '100 USD',
  });

  return cells;
}

export default function Spreadsheet() {
  const [cells, setCells] = useState<Map<string, Cell>>(createMockCells());
  const [selectedCell, setSelectedCell] = useState<CellAddress | null>(null);
  const [editingCell, setEditingCell] = useState<CellAddress | null>(null);
  const [formulaBarValue, setFormulaBarValue] = useState('');
  const [displayMode, setDisplayMode] = useState<DisplayMode>('AsEntered');
  // Mirrors the backend's dirty flag (WorkbookInfo.is_dirty); only ever set from it.
  const [isDirty, setIsDirty] = useState(false);
  // Mirrors the backend's undo history (get_history_state); re-read wherever
  // the dirty flag is.
  const [historyState, setHistoryState] = useState<HistoryState>(NO_HISTORY);
  // Bumped after an undo or redo so the grid re-reads column widths and row
  // heights, which a step can change without changing the cells.
  const [layoutVersion, setLayoutVersion] = useState(0);
  const [loadWarnings, setLoadWarnings] = useState<LoadWarning[]>([]);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [loadingMessage, setLoadingMessage] = useState('Loading...');
  const [workbookName, setWorkbookName] = useState('Untitled');
  const [showPreferences, setShowPreferences] = useState(false);
  const [showExamplePicker, setShowExamplePicker] = useState(false);
  const [showNamedRanges, setShowNamedRanges] = useState(false);
  const [sheetNames, setSheetNames] = useState<string[]>(['Sheet1']);
  const [activeSheetIndex, setActiveSheetIndex] = useState(0);
  const [renamingSheetIndex, setRenamingSheetIndex] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState('');
  // Whether committing the edit keeps the unit of the cell it overwrites (a
  // bare number typed over "10 m" stays in metres; the backend applies the
  // rule). Set when an edit starts in a cell; a value typed in the formula
  // bar for a cell selected without editing it is taken as typed.
  const [keepUnit, setKeepUnit] = useState(false);
  // The text the current edit started with, so the grid can tell whether it
  // was modified. Captured when the edit starts.
  const [editStartValue, setEditStartValue] = useState('');
  const [cellNamedRange, setCellNamedRange] = useState<string | null>(null);
  const [editingNamedRange, setEditingNamedRange] = useState(false);
  const [namedRangeEditValue, setNamedRangeEditValue] = useState('');
  const [deleteConfirm, setDeleteConfirm] = useState<{
    type: 'column' | 'row';
    identifier: string | number;
  } | null>(null);

  const addToast = useCallback(
    (message: string, type: 'info' | 'success' | 'warning' | 'error' = 'info') => {
      const id = Date.now().toString();
      setToasts((prev) => [...prev, { id, message, type }]);
    },
    []
  );

  const removeToast = (id: string) => {
    setToasts((prev) => prev.filter((toast) => toast.id !== id));
  };

  /** Re-read what Undo and Redo would do. */
  const refreshHistoryState = useCallback(async () => {
    try {
      setHistoryState(await tauriApi.getHistoryState());
    } catch (error) {
      console.error('Failed to read the undo history:', errorMessage(error));
      setHistoryState(NO_HISTORY);
    }
  }, []);

  /**
   * Reload the cells of a sheet, the sheet names, the display mode and the
   * undo history. With no sheet (after New, Open, an undo or deleting a
   * sheet) the sheet shown is the one the backend made active. Resolves to
   * the sheet shown and its cells, or null if reading them failed.
   */
  const loadCellsFromBackend = useCallback(
    async (sheetIndex?: number): Promise<{ index: number; cells: Map<string, Cell> } | null> => {
      void refreshHistoryState();
      try {
        const [workbookInfo, mode] = await Promise.all([
          tauriApi.getWorkbookInfo(),
          tauriApi.getDisplayMode(),
        ]);
        const index = sheetIndex ?? workbookInfo.active_sheet_index;
        const cellsData = await tauriApi.getSheetCells(index);

        const newCells = new Map<string, Cell>();
        for (const [address, cellData] of cellsData) {
          newCells.set(address, toCell(cellData));
        }

        setCells(newCells);
        setSheetNames(workbookInfo.sheet_names);
        setActiveSheetIndex(index);
        setIsDirty(workbookInfo.is_dirty);
        // The display mode is saved with the workbook; follow the open file.
        setDisplayMode(mode);
        return { index, cells: newCells };
      } catch (error) {
        addToast(`Failed to load cells: ${errorMessage(error)}`, 'error');
        return null;
      }
    },
    [addToast, refreshHistoryState]
  );

  const dismissLoadWarnings = useCallback(() => setLoadWarnings([]), []);

  /**
   * Re-read the backend's unsaved-changes flag and undo history after a
   * change that does not reload cells.
   */
  const refreshDirtyFlag = useCallback(async () => {
    void refreshHistoryState();
    try {
      const info = await tauriApi.getWorkbookInfo();
      setIsDirty(info.is_dirty);
    } catch (error) {
      console.error('Failed to read workbook state:', errorMessage(error));
    }
  }, [refreshHistoryState]);

  // Initialize workbook on mount
  useEffect(() => {
    const initWorkbook = async () => {
      try {
        await tauriApi.createWorkbook('Untitled');
        await loadCellsFromBackend();
        addToast('Workbook initialized', 'success');
      } catch (error) {
        addToast(`Failed to initialize: ${errorMessage(error)}`, 'error');
      }
    };
    initWorkbook();
  }, [addToast, loadCellsFromBackend]);

  const handleCellSelect = async (address: CellAddress) => {
    setSelectedCell(address);
    setEditingCell(null); // Stop editing when selecting a different cell
    setKeepUnit(false);
    setEditingNamedRange(false); // Stop editing named range

    // Update formula bar
    const cellAddr = getCellAddress(address.col, address.row);
    setFormulaBarValue(cells.get(cellAddr)?.editText ?? '');

    // Fetch named range for this cell
    try {
      const namedRange = await tauriApi.getNamedRangeForCell(activeSheetIndex, cellAddr);
      setCellNamedRange(namedRange);
    } catch (error) {
      console.error('Error fetching named range:', errorMessage(error));
      setCellNamedRange(null);
    }
  };

  // Removed parseInputValue - now handled by backend

  const handleCellEdit = async (address: CellAddress, value: string) => {
    const cellAddr = getCellAddress(address.col, address.row);

    try {
      // Set the cell (backend will recalculate all dependent cells, and
      // decides whether a bare number keeps the cell's unit)
      await tauriApi.setCell(cellAddr, value, activeSheetIndex, keepUnit);

      // Reload all cells from backend to get recalculated values
      await loadCellsFromBackend(activeSheetIndex);

      setEditingCell(null);
      setSelectedCell(address);
      setKeepUnit(false);
    } catch (error) {
      addToast(`Failed to set cell: ${errorMessage(error)}`, 'error');
      setEditingCell(null);
      setKeepUnit(false);
    }
  };

  // Leaving edit mode without committing must not touch the cell.
  const handleCancelEdit = (address: CellAddress) => {
    setEditingCell(null);
    setSelectedCell(address);
    setKeepUnit(false);
  };

  const handleCellDoubleClick = (address: CellAddress) => {
    // Initialize formula bar with cell's current value when editing starts
    const cellAddr = getCellAddress(address.col, address.row);
    const initialValue = cells.get(cellAddr)?.editText ?? '';

    setKeepUnit(true);
    setEditStartValue(initialValue);
    setFormulaBarValue(initialValue);
    setEditingCell(address);
  };

  const handleFormulaBarEdit = () => {
    if (selectedCell) {
      handleCellEdit(selectedCell, formulaBarValue);
    }
  };

  const handleDisplayModeChange = async (mode: DisplayMode) => {
    try {
      setDisplayMode(mode);
      await tauriApi.setDisplayMode(mode);
      await loadCellsFromBackend(activeSheetIndex); // Reload cells with new display mode
      addToast(`Display mode changed to ${mode}`, 'success');
    } catch (error) {
      addToast(`Failed to change display mode: ${errorMessage(error)}`, 'error');
    }
  };

  const handleNew = async () => {
    if (isDirty && !confirm('You have unsaved changes. Create new workbook?')) {
      return;
    }

    try {
      setLoadingMessage('Creating new workbook...');
      setIsLoading(true);
      await tauriApi.createWorkbook('Untitled');
      setCells(new Map());
      setSelectedCell(null);
      await refreshDirtyFlag();
      setWorkbookName('Untitled');
      setSheetNames(['Sheet1']);
      setActiveSheetIndex(0);
      addToast('New workbook created', 'success');
    } catch (error) {
      addToast(`Failed to create workbook: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  /**
   * Load a workbook file, reload the grid, and show what the load could not
   * read (if anything).
   */
  const openWorkbookAt = async (
    path: string,
    labels: { loading: string; success: string; withWarnings: string; failure: string }
  ) => {
    try {
      setLoadingMessage(labels.loading);
      setIsLoading(true);
      await tauriApi.loadWorkbook(path);
      await loadCellsFromBackend();

      const info = await tauriApi.getWorkbookInfo();
      setWorkbookName(info.name);
      setIsDirty(info.is_dirty);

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
      setIsLoading(false);
    }
  };

  const workbookLabels = {
    loading: 'Opening workbook...',
    success: 'Workbook loaded successfully',
    withWarnings: 'Workbook loaded',
    failure: 'Failed to open workbook',
  };

  const handleOpen = async () => {
    let filePath: string | null;
    try {
      filePath = await tauriApi.openFileDialog();
    } catch (error) {
      addToast(`Failed to open workbook: ${errorMessage(error)}`, 'error');
      return;
    }
    if (!filePath) return;
    await openWorkbookAt(filePath, workbookLabels);
  };

  const handleOpenRecent = async (path: string) => {
    await openWorkbookAt(path, workbookLabels);
  };

  const handleSave = async () => {
    try {
      setLoadingMessage('Saving workbook...');
      setIsLoading(true);

      // Check if we have a current file
      const currentFile = await tauriApi.getCurrentFile();
      if (currentFile) {
        await tauriApi.saveWorkbook(currentFile);
        await refreshDirtyFlag();
        addToast('Workbook saved successfully', 'success');
      } else {
        // No current file, do Save As
        await handleSaveAs();
      }
    } catch (error) {
      addToast(`Failed to save workbook: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const handleSaveAs = async () => {
    try {
      const filePath = await tauriApi.saveFileDialog();
      if (!filePath) return;

      setLoadingMessage('Saving workbook...');
      setIsLoading(true);
      await tauriApi.saveWorkbook(filePath);
      await refreshDirtyFlag();

      addToast('Workbook saved successfully', 'success');
    } catch (error) {
      addToast(`Failed to save workbook: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const getSelectedCellUnit = (): string | undefined => {
    if (!selectedCell) return undefined;
    const cellAddr = getCellAddress(selectedCell.col, selectedCell.row);
    const cell = cells.get(cellAddr);
    return cell?.storageUnit || cell?.displayUnit;
  };

  /**
   * Undo or redo one step, then reload everything a step can change (cells,
   * sheets, display mode, sizes, the selected cell's name) as after opening
   * a file.
   */
  const handleHistoryStep = async (direction: 'undo' | 'redo') => {
    try {
      const label = direction === 'undo' ? await tauriApi.undo() : await tauriApi.redo();
      setEditingCell(null);
      setKeepUnit(false);
      setEditingNamedRange(false);
      const shown = await loadCellsFromBackend();
      setLayoutVersion((version) => version + 1);
      if (shown && selectedCell) {
        const cellAddr = getCellAddress(selectedCell.col, selectedCell.row);
        setFormulaBarValue(shown.cells.get(cellAddr)?.editText ?? '');
        try {
          setCellNamedRange(await tauriApi.getNamedRangeForCell(shown.index, cellAddr));
        } catch (error) {
          console.error('Error fetching named range:', errorMessage(error));
          setCellNamedRange(null);
        }
      }
      addToast(`${direction === 'undo' ? 'Undid' : 'Redid'} ${label}`, 'success');
    } catch (error) {
      addToast(`Failed to ${direction}: ${errorMessage(error)}`, 'error');
      await refreshHistoryState();
    }
  };

  const handleUndo = () => handleHistoryStep('undo');
  const handleRedo = () => handleHistoryStep('redo');

  const handleOpenPreferences = () => {
    setShowPreferences(true);
  };

  const handleClosePreferences = () => {
    setShowPreferences(false);
    // Choosing CGS or MKS applies at once, and Cancel restores what the
    // dialog opened with: both are steps in the history.
    refreshDirtyFlag();
  };

  const handleSavePreferences = async () => {
    // Reload cells to apply new preferences
    await loadCellsFromBackend(activeSheetIndex);
    addToast('Unit preferences saved', 'success');
  };

  const handleDebugExport = async () => {
    try {
      await tauriApi.exportDebugToClipboard(activeSheetIndex);
      addToast('Debug info copied to clipboard', 'success');
    } catch (error) {
      addToast(`Failed to export debug info: ${errorMessage(error)}`, 'error');
    }
  };

  const handleExportExcel = async () => {
    try {
      // Generate default filename from current workbook
      const currentFile = await tauriApi.getCurrentFile();
      let defaultPath: string | undefined;

      if (currentFile) {
        // Replace .usheet extension with .xlsx
        defaultPath = currentFile.replace(/\.usheet(\.json)?$/, '.xlsx');
      } else {
        // No file loaded, use workbook name
        defaultPath = `${workbookName}.xlsx`;
      }

      const filePath = await tauriApi.saveExcelFileDialog(defaultPath);
      if (!filePath) return;

      setLoadingMessage('Exporting to Excel...');
      setIsLoading(true);
      await tauriApi.exportToExcel(filePath);
      addToast('Workbook exported to Excel successfully', 'success');
    } catch (error) {
      addToast(`Failed to export to Excel: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const handleOpenExampleDialog = () => {
    setShowExamplePicker(true);
  };

  const handleCloseExamplePicker = () => {
    setShowExamplePicker(false);
  };

  const handleOpenNamedRanges = () => {
    setShowNamedRanges(true);
  };

  const handleCloseNamedRanges = () => {
    setShowNamedRanges(false);
    // The dialog may have created or deleted names
    refreshDirtyFlag();
  };

  const handleSelectExample = async (filename: string) => {
    let examplePath: string;
    try {
      examplePath = await tauriApi.getExampleWorkbookPath(filename);
    } catch (error) {
      addToast(`Failed to open example: ${errorMessage(error)}`, 'error');
      return;
    }
    await openWorkbookAt(examplePath, {
      loading: 'Opening example...',
      success: 'Example loaded successfully',
      withWarnings: 'Example loaded',
      failure: 'Failed to open example',
    });
  };

  const handleSheetChange = async (index: number) => {
    try {
      await tauriApi.setActiveSheet(index);
      await loadCellsFromBackend(index);
      setSelectedCell(null); // Clear selection when switching sheets
    } catch (error) {
      addToast(`Failed to switch sheet: ${errorMessage(error)}`, 'error');
    }
  };

  const handleAddSheet = async () => {
    try {
      const newIndex = await tauriApi.addSheet();
      await tauriApi.setActiveSheet(newIndex); // Switch to new sheet
      await loadCellsFromBackend(newIndex); // Reload sheet names and the new sheet's cells
      addToast('New sheet created', 'success');
    } catch (error) {
      addToast(`Failed to add sheet: ${errorMessage(error)}`, 'error');
    }
  };

  const handleSheetDoubleClick = (index: number, currentName: string) => {
    setRenamingSheetIndex(index);
    setRenameValue(currentName);
  };

  const handleRenameSheet = async () => {
    if (renamingSheetIndex === null || !renameValue.trim()) {
      setRenamingSheetIndex(null);
      return;
    }

    try {
      await tauriApi.renameSheet(renamingSheetIndex, renameValue.trim());
      await loadCellsFromBackend(activeSheetIndex); // Reload to get updated sheet names
      setRenamingSheetIndex(null);
      addToast('Sheet renamed successfully', 'success');
    } catch (error) {
      addToast(`Failed to rename sheet: ${errorMessage(error)}`, 'error');
      setRenamingSheetIndex(null);
    }
  };

  const handleRenameCancelOrBlur = () => {
    setRenamingSheetIndex(null);
  };

  const handleStartEditingNamedRange = () => {
    setEditingNamedRange(true);
    setNamedRangeEditValue(cellNamedRange || '');
  };

  const handleSaveNamedRange = async () => {
    if (!selectedCell) {
      setEditingNamedRange(false);
      return;
    }

    const cellAddr = getCellAddress(selectedCell.col, selectedCell.row);
    const trimmedValue = namedRangeEditValue.trim();

    // If value hasn't changed, just cancel editing
    if (trimmedValue === (cellNamedRange || '')) {
      setEditingNamedRange(false);
      return;
    }

    try {
      if (trimmedValue === '') {
        // Delete the named range if empty (user cleared it)
        if (cellNamedRange) {
          await tauriApi.deleteNamedRange(cellNamedRange);
          setCellNamedRange(null);
          addToast('Named range deleted', 'success');
        }
      } else {
        if (cellNamedRange) {
          // Rename in one step, so a rejected name leaves the old one in place
          await tauriApi.renameNamedRange(cellNamedRange, trimmedValue);
        } else {
          await tauriApi.createNamedRange(trimmedValue, activeSheetIndex, cellAddr);
        }
        setCellNamedRange(trimmedValue);
        addToast('Named range saved', 'success');
      }
      setEditingNamedRange(false);
    } catch (error) {
      addToast(`Failed to save named range: ${errorMessage(error)}`, 'error');
      setEditingNamedRange(false);
    }
    await refreshDirtyFlag();
  };

  const handleCancelNamedRangeEdit = () => {
    setEditingNamedRange(false);
    setNamedRangeEditValue('');
  };

  const handleDeleteSheet = async (index: number, sheetName: string) => {
    if (sheetNames.length <= 1) {
      addToast('Cannot delete the last sheet', 'error');
      return;
    }

    try {
      // Check if sheet has any data
      const hasData = await tauriApi.sheetHasData(index);

      // Only show confirmation if sheet has data
      if (
        hasData &&
        !confirm(
          `Are you sure you want to delete sheet "${sheetName}"? You can undo this with Undo.`
        )
      ) {
        return;
      }

      await tauriApi.deleteSheet(index);
      await loadCellsFromBackend(); // Reload to get updated sheet names and active sheet
      addToast('Sheet deleted successfully', 'success');
    } catch (error) {
      addToast(`Failed to delete sheet: ${errorMessage(error)}`, 'error');
    }
  };

  // Column and row operations
  const handleInsertColumnBefore = async (col: string) => {
    try {
      setLoadingMessage('Inserting column...');
      setIsLoading(true);
      await tauriApi.insertColumnBefore(col, activeSheetIndex);
      await loadCellsFromBackend(activeSheetIndex);
      addToast(`Column inserted before ${col}`, 'success');
    } catch (error) {
      addToast(`Failed to insert column: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const handleInsertColumnAfter = async (col: string) => {
    try {
      setLoadingMessage('Inserting column...');
      setIsLoading(true);
      await tauriApi.insertColumnAfter(col, activeSheetIndex);
      await loadCellsFromBackend(activeSheetIndex);
      addToast(`Column inserted after ${col}`, 'success');
    } catch (error) {
      addToast(`Failed to insert column: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const handleInsertRowBefore = async (row: number) => {
    try {
      setLoadingMessage('Inserting row...');
      setIsLoading(true);
      await tauriApi.insertRowBefore(row, activeSheetIndex);
      await loadCellsFromBackend(activeSheetIndex);
      addToast(`Row inserted before ${row}`, 'success');
    } catch (error) {
      addToast(`Failed to insert row: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const handleInsertRowAfter = async (row: number) => {
    try {
      setLoadingMessage('Inserting row...');
      setIsLoading(true);
      await tauriApi.insertRowAfter(row, activeSheetIndex);
      await loadCellsFromBackend(activeSheetIndex);
      addToast(`Row inserted after ${row}`, 'success');
    } catch (error) {
      addToast(`Failed to insert row: ${errorMessage(error)}`, 'error');
    } finally {
      setIsLoading(false);
    }
  };

  const handleDeleteColumn = (col: string) => {
    setDeleteConfirm({ type: 'column', identifier: col });
  };

  const handleDeleteRow = (row: number) => {
    setDeleteConfirm({ type: 'row', identifier: row });
  };

  const handleConfirmDelete = async () => {
    if (!deleteConfirm) return;

    try {
      setLoadingMessage(`Deleting ${deleteConfirm.type === 'column' ? 'column' : 'row'}...`);
      setIsLoading(true);

      if (deleteConfirm.type === 'column') {
        await tauriApi.deleteColumn(deleteConfirm.identifier as string, activeSheetIndex);
        addToast(`Column ${deleteConfirm.identifier} deleted`, 'success');
      } else {
        await tauriApi.deleteRow(deleteConfirm.identifier as number, activeSheetIndex);
        addToast(`Row ${deleteConfirm.identifier} deleted`, 'success');
      }

      await loadCellsFromBackend(activeSheetIndex);
      setDeleteConfirm(null);
    } catch (error) {
      addToast(`Failed to delete: ${errorMessage(error)}`, 'error');
      setDeleteConfirm(null);
    } finally {
      setIsLoading(false);
    }
  };

  const handleCancelDelete = () => {
    setDeleteConfirm(null);
  };

  // Keyboard shortcuts. The listener is registered once and always calls the
  // latest handler, so it sees current state without re-subscribing.
  const shortcutHandlerRef = useRef<(e: KeyboardEvent) => void>(() => {});
  useEffect(() => {
    shortcutHandlerRef.current = (e: KeyboardEvent) => {
      // Check for Ctrl/Cmd key combinations
      const isMod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();

      if (isMod && !e.altKey && (key === 'z' || key === 'y')) {
        // Ctrl/Cmd+Z undoes; Ctrl/Cmd+Y and Ctrl/Cmd+Shift+Z redo. In the cell
        // editor, the formula bar, any other text field or a dialog the keys
        // belong to that control (the browser's own text undo).
        if (editingCell || isKeyForAnotherControl(e)) return;
        e.preventDefault();
        const redo = key === 'y' || e.shiftKey;
        if (redo ? historyState.can_redo : historyState.can_undo) {
          handleHistoryStep(redo ? 'redo' : 'undo');
        }
      } else if (isMod && e.key === 'Tab') {
        // Ctrl+Tab (or Cmd+Tab on Mac) cycles through sheet tabs
        e.preventDefault();
        if (sheetNames.length > 1) {
          const direction = e.shiftKey ? -1 : 1;
          const newIndex = (activeSheetIndex + direction + sheetNames.length) % sheetNames.length;
          handleSheetChange(newIndex);
        }
      } else if (isMod && e.key === 's') {
        e.preventDefault();
        handleSave();
      } else if (isMod && e.shiftKey && e.key === 'S') {
        e.preventDefault();
        handleSaveAs();
      } else if (isMod && e.key === 'o') {
        e.preventDefault();
        handleOpen();
      } else if (isMod && e.key === 'n') {
        e.preventDefault();
        handleNew();
      } else if (
        (e.key === 'Delete' || e.key === 'Backspace') &&
        selectedCell &&
        !editingCell &&
        !isKeyForAnotherControl(e)
      ) {
        // Clear selected cell when Delete or Backspace is pressed (not in
        // edit mode, and not while typing in the formula bar or a dialog)
        e.preventDefault();
        handleCellEdit(selectedCell, '');
      }
    };
  });

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => shortcutHandlerRef.current(e);
    document.addEventListener('keydown', handleKeyDown);
    return () => document.removeEventListener('keydown', handleKeyDown);
  }, []);

  return (
    <>
      {isLoading && <LoadingOverlay message={loadingMessage} />}
      <ToastContainer toasts={toasts} onRemove={removeToast} />
      {loadWarnings.length > 0 && (
        <LoadWarningsDialog warnings={loadWarnings} onClose={dismissLoadWarnings} />
      )}
      {deleteConfirm && (
        <DeleteConfirmDialog
          type={deleteConfirm.type}
          identifier={deleteConfirm.identifier}
          onConfirm={handleConfirmDelete}
          onCancel={handleCancelDelete}
        />
      )}
      <UnitPreferencesDialog
        isOpen={showPreferences}
        onClose={handleClosePreferences}
        onSave={handleSavePreferences}
        sheetIndex={activeSheetIndex}
      />
      <ExamplePickerDialog
        isOpen={showExamplePicker}
        onClose={handleCloseExamplePicker}
        onSelectExample={handleSelectExample}
      />
      <NamedRangesDialog
        isOpen={showNamedRanges}
        onClose={handleCloseNamedRanges}
        currentSheetIndex={activeSheetIndex}
      />
      <div className="h-screen w-screen flex flex-col bg-white">
        {/* Title bar */}
        <div className="bg-gray-800 text-white px-4 py-2">
          <h1 className="text-lg font-bold">
            Unicel - {workbookName}
            {isDirty && ' *'}
          </h1>
        </div>

        {/* Ribbon */}
        <Ribbon
          displayMode={displayMode}
          onDisplayModeChange={handleDisplayModeChange}
          onNew={handleNew}
          onOpen={handleOpen}
          onOpenRecent={handleOpenRecent}
          onSave={handleSave}
          onSaveAs={handleSaveAs}
          onOpenPreferences={handleOpenPreferences}
          onOpenNamedRanges={handleOpenNamedRanges}
          onDebugExport={handleDebugExport}
          onExportExcel={handleExportExcel}
          onOpenExampleDialog={handleOpenExampleDialog}
          isDirty={isDirty}
          historyState={historyState}
          onUndo={handleUndo}
          onRedo={handleRedo}
        />

        {/* Formula bar */}
        <div className="border-b border-gray-300 p-2 bg-gray-50">
          <div className="flex items-center gap-2">
            {selectedCell &&
              (editingNamedRange ? (
                <input
                  type="text"
                  className="px-2 py-1 border border-blue-500 rounded text-sm focus:outline-none min-w-[80px]"
                  value={namedRangeEditValue}
                  onChange={(e) => setNamedRangeEditValue(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      handleSaveNamedRange();
                    } else if (e.key === 'Escape') {
                      handleCancelNamedRangeEdit();
                    }
                  }}
                  onBlur={handleSaveNamedRange}
                  placeholder={getCellAddress(selectedCell.col, selectedCell.row)}
                  autoFocus
                  autoComplete="off"
                  autoCorrect="off"
                  autoCapitalize="off"
                  spellCheck={false}
                />
              ) : (
                <span
                  className="text-sm font-semibold text-gray-700 cursor-pointer hover:bg-gray-200 px-2 py-1 rounded transition-colors min-w-[60px]"
                  onClick={handleStartEditingNamedRange}
                  title="Click to edit named range"
                >
                  {cellNamedRange || getCellAddress(selectedCell.col, selectedCell.row)}
                </span>
              ))}
            <input
              type="text"
              className="flex-1 px-2 py-1 border border-gray-300 rounded text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
              value={formulaBarValue}
              onChange={(e) => setFormulaBarValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  handleFormulaBarEdit();
                }
              }}
              placeholder="Select a cell to edit..."
              disabled={!selectedCell}
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="off"
              spellCheck={false}
            />
          </div>
        </div>

        {/* Sheet tabs */}
        <div className="border-b border-gray-300 bg-gray-50 px-2 py-1 flex gap-1 items-center">
          {sheetNames.map((name, index) => (
            <div key={index} className="relative">
              {renamingSheetIndex === index ? (
                <input
                  type="text"
                  className="px-3 py-1 border border-blue-500 rounded-t text-sm font-semibold focus:outline-none"
                  value={renameValue}
                  onChange={(e) => setRenameValue(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      handleRenameSheet();
                    } else if (e.key === 'Escape') {
                      handleRenameCancelOrBlur();
                    }
                  }}
                  onBlur={handleRenameCancelOrBlur}
                  autoFocus
                  autoComplete="off"
                  autoCorrect="off"
                  autoCapitalize="off"
                  spellCheck={false}
                />
              ) : (
                <button
                  className={`px-3 py-1 border border-gray-300 rounded-t text-sm font-semibold transition-colors flex items-center gap-2 ${
                    index === activeSheetIndex
                      ? 'bg-white border-b-transparent'
                      : 'bg-gray-200 hover:bg-gray-100'
                  }`}
                  onClick={() => handleSheetChange(index)}
                  onDoubleClick={() => handleSheetDoubleClick(index, name)}
                >
                  <span>{name}</span>
                  {sheetNames.length > 1 && (
                    <span
                      className="text-gray-500 hover:text-red-600 transition-colors"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleDeleteSheet(index, name);
                      }}
                      title="Delete sheet"
                      aria-label={`Delete sheet ${name}`}
                    >
                      ×
                    </span>
                  )}
                </button>
              )}
            </div>
          ))}
          <button
            className="px-3 py-1 text-gray-600 hover:text-gray-800 hover:bg-gray-100 rounded text-sm font-bold transition-colors"
            onClick={handleAddSheet}
            title="Add new sheet"
            aria-label="Add new sheet"
          >
            +
          </button>
        </div>

        {/* Grid */}
        <div className="flex-1 overflow-hidden">
          <Grid
            cells={cells}
            selectedCell={selectedCell}
            editingCell={editingCell}
            editValue={formulaBarValue}
            editStartValue={editStartValue}
            onEditValueChange={setFormulaBarValue}
            onCellSelect={handleCellSelect}
            onCellEdit={handleCellEdit}
            onCancelEdit={handleCancelEdit}
            onCellDoubleClick={handleCellDoubleClick}
            activeSheetIndex={activeSheetIndex}
            onInsertColumnBefore={handleInsertColumnBefore}
            onInsertColumnAfter={handleInsertColumnAfter}
            onInsertRowBefore={handleInsertRowBefore}
            onInsertRowAfter={handleInsertRowAfter}
            onDeleteColumn={handleDeleteColumn}
            onDeleteRow={handleDeleteRow}
            onLayoutChange={refreshDirtyFlag}
            layoutVersion={layoutVersion}
          />
        </div>

        {/* Status bar */}
        <StatusBar
          displayMode={displayMode}
          autoRecalculate={true}
          cellCount={cells.size}
          selectedCell={selectedCell}
          cellUnit={getSelectedCellUnit()}
          onSelectCell={setSelectedCell}
          sheetIndex={activeSheetIndex}
        />
      </div>
    </>
  );
}
