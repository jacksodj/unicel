import { useState } from 'react';
import Grid from './Grid';
import Ribbon from './Ribbon';
import StatusBar from './StatusBar';
import FormulaBar from './FormulaBar';
import SheetTabs from './SheetTabs';
import { ToastContainer } from './Toast';
import { LoadingOverlay } from './LoadingSpinner';
import UnitPreferencesDialog from './UnitPreferencesDialog';
import ExamplePickerDialog from './ExamplePickerDialog';
import NamedRangesDialog from './NamedRangesDialog';
import { DeleteConfirmDialog } from './DeleteConfirmDialog';
import LoadWarningsDialog from './LoadWarningsDialog';
import type { CellAddress } from '../types/workbook';
import { getCellAddress } from '../lib/address';
import { useToasts } from '../hooks/useToasts';
import { useLoadingOverlay } from '../hooks/useLoadingOverlay';
import { useHistory, type HistoryDirection } from '../hooks/useHistory';
import { useWorkbookView } from '../hooks/useWorkbookView';
import { useWorkbookFile } from '../hooks/useWorkbookFile';
import { useSelectionAndEditing } from '../hooks/useSelectionAndEditing';
import { useCellName } from '../hooks/useCellName';
import { useSheets } from '../hooks/useSheets';
import { useDisplayPreferences } from '../hooks/useDisplayPreferences';
import { useStructureEdits } from '../hooks/useStructureEdits';
import { useAppShortcuts } from '../hooks/useAppShortcuts';

/**
 * The application window. It composes the hooks that own each part of the
 * UI state and wires them to the components; it holds no logic of its own
 * beyond the few steps that span two hooks (selecting a cell also looks up
 * its name; an undo also resets the editors).
 */
export default function Spreadsheet() {
  const { toasts, addToast, removeToast } = useToasts();
  const overlay = useLoadingOverlay();
  const history = useHistory(addToast);
  const view = useWorkbookView(addToast, history.refreshHistory);
  const editing = useSelectionAndEditing({
    cells: view.cells,
    activeSheetIndex: view.activeSheetIndex,
    reload: view.reload,
    addToast,
  });
  const cellName = useCellName({ addToast, refreshDirtyFlag: view.refreshDirtyFlag });
  const file = useWorkbookFile({
    view,
    addToast,
    overlay,
    onNewWorkbook: () => editing.setSelectedCell(null),
  });
  const sheets = useSheets({
    view,
    addToast,
    onSheetChanged: () => editing.setSelectedCell(null),
  });
  const display = useDisplayPreferences({ view, addToast });
  const structure = useStructureEdits({
    activeSheetIndex: view.activeSheetIndex,
    reload: view.reload,
    addToast,
    overlay,
  });
  const [showNamedRanges, setShowNamedRanges] = useState(false);

  const handleCellSelect = async (address: CellAddress) => {
    editing.select(address);
    cellName.stopEditing();
    await cellName.lookup(view.activeSheetIndex, getCellAddress(address.col, address.row));
  };

  /**
   * Undo or redo one step, then reload everything a step can change (cells,
   * sheets, display mode, sizes, the selected cell's name) as after opening
   * a file.
   */
  const handleHistoryStep = (direction: HistoryDirection) =>
    history.step(direction, async () => {
      editing.stopEditing();
      cellName.stopEditing();
      const shown = await view.reload();
      history.bumpLayoutVersion();
      if (shown && editing.selectedCell) {
        const { col, row } = editing.selectedCell;
        editing.showSelectedCellText(shown.cells);
        await cellName.lookup(shown.index, getCellAddress(col, row));
      }
    });

  const handleCloseNamedRanges = () => {
    setShowNamedRanges(false);
    // The dialog may have created or deleted names
    view.refreshDirtyFlag();
  };

  useAppShortcuts({
    selectedCell: editing.selectedCell,
    editingCell: editing.editingCell,
    historyState: history.historyState,
    undo: () => handleHistoryStep('undo'),
    redo: () => handleHistoryStep('redo'),
    cycleSheet: sheets.cycle,
    save: file.save,
    saveAs: file.saveAs,
    open: file.open,
    newWorkbook: file.newWorkbook,
    clearCell: (address) => editing.commit(address, ''),
  });

  return (
    <>
      {overlay.isLoading && <LoadingOverlay message={overlay.message} />}
      <ToastContainer toasts={toasts} onRemove={removeToast} />
      {file.loadWarnings.length > 0 && (
        <LoadWarningsDialog warnings={file.loadWarnings} onClose={file.dismissLoadWarnings} />
      )}
      {structure.pendingDelete && (
        <DeleteConfirmDialog
          type={structure.pendingDelete.type}
          identifier={structure.pendingDelete.identifier}
          onConfirm={structure.confirmDelete}
          onCancel={structure.cancelDelete}
        />
      )}
      <UnitPreferencesDialog
        isOpen={display.isPreferencesOpen}
        onClose={display.closePreferences}
        onSave={display.preferencesSaved}
        sheetIndex={view.activeSheetIndex}
      />
      <ExamplePickerDialog
        isOpen={file.isExamplePickerOpen}
        onClose={file.closeExamplePicker}
        onSelectExample={file.openExample}
      />
      <NamedRangesDialog
        isOpen={showNamedRanges}
        onClose={handleCloseNamedRanges}
        currentSheetIndex={view.activeSheetIndex}
      />
      <div className="h-screen w-screen flex flex-col bg-white">
        <div className="bg-gray-800 text-white px-4 py-2">
          <h1 className="text-lg font-bold">
            Unicel - {file.workbookName}
            {view.isDirty && ' *'}
          </h1>
        </div>

        <Ribbon
          displayMode={display.displayMode}
          onDisplayModeChange={display.changeDisplayMode}
          onNew={file.newWorkbook}
          onOpen={file.open}
          onOpenRecent={file.openRecent}
          onSave={file.save}
          onSaveAs={file.saveAs}
          onOpenPreferences={display.openPreferences}
          onOpenNamedRanges={() => setShowNamedRanges(true)}
          onDebugExport={file.exportDebugInfo}
          onExportExcel={file.exportExcel}
          onOpenExampleDialog={file.openExamplePicker}
          isDirty={view.isDirty}
          historyState={history.historyState}
          onUndo={() => handleHistoryStep('undo')}
          onRedo={() => handleHistoryStep('redo')}
        />

        <FormulaBar
          selectedCell={editing.selectedCell}
          cellName={cellName}
          onSaveName={() => cellName.save(editing.selectedCell, view.activeSheetIndex)}
          value={editing.editValue}
          onChange={editing.setEditValue}
          onCommit={editing.commitFormulaBar}
        />

        <SheetTabs sheets={sheets} />

        <div className="flex-1 overflow-hidden">
          <Grid
            cells={view.cells}
            selectedCell={editing.selectedCell}
            editingCell={editing.editingCell}
            editValue={editing.editValue}
            editStartValue={editing.editStartValue}
            onEditValueChange={editing.setEditValue}
            onCellSelect={handleCellSelect}
            onCellEdit={editing.commit}
            onCancelEdit={editing.cancel}
            onCellDoubleClick={editing.startEdit}
            activeSheetIndex={view.activeSheetIndex}
            onInsertColumnBefore={structure.insertColumnBefore}
            onInsertColumnAfter={structure.insertColumnAfter}
            onInsertRowBefore={structure.insertRowBefore}
            onInsertRowAfter={structure.insertRowAfter}
            onDeleteColumn={structure.requestDeleteColumn}
            onDeleteRow={structure.requestDeleteRow}
            onLayoutChange={view.refreshDirtyFlag}
            layoutVersion={history.layoutVersion}
          />
        </div>

        <StatusBar
          displayMode={display.displayMode}
          autoRecalculate={true}
          cellCount={view.cells.size}
          selectedCell={editing.selectedCell}
          cellUnit={editing.selectedCellUnit}
          onSelectCell={editing.setSelectedCell}
          sheetIndex={view.activeSheetIndex}
        />
      </div>
    </>
  );
}
