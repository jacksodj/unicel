/**
 * The iOS read-only viewer (App.tsx shows it on iPhone and iPad).
 *
 * It opens workbooks (picked, bundled examples, or sent from other apps),
 * shows them in any display mode with the workbook's unit preferences,
 * lists what a load could not read, and exports to Excel. Changing the
 * display mode or the unit preferences changes the open workbook for the
 * session only: the viewer never saves (D59). Cells come from the backend
 * with their display text already computed (`useMobileWorkbook`).
 */

import { useCallback, useState } from 'react';
import { MobileGrid } from './MobileGrid';
import { MobileToolbar } from './MobileToolbar';
import { MobileStatusBar } from './MobileStatusBar';
import { ErrorBoundary } from './ErrorBoundary';
import { LoadingSpinner } from './LoadingSpinner';
import { MobileHome, MobileOpenError } from './MobileHome';
import { MobileLoadWarningsSheet } from './MobileLoadWarningsSheet';
import { MobileUnitPreferencesSheet } from './MobileUnitPreferencesSheet';
import { MobileExportSheet, type ExportOutcome } from './MobileExportSheet';
import { MobileToasts } from './MobileToasts';
import { ReportBugDialog } from './ReportBugDialog';
import { useMobile } from '../../hooks/useMobile';
import { useFileOpening } from '../../hooks/useFileOpening';
import { useMobileWorkbook } from '../../hooks/useMobileWorkbook';
import { useDisplayPreferences } from '../../hooks/useDisplayPreferences';
import { useToasts } from '../../hooks/useToasts';
import { tauriApi } from '../../api/tauri';
import { errorMessage } from '../../api/errors';
import { bugReportMailto } from '../../lib/bugReport';
import { openUrl as openExternal } from '@tauri-apps/plugin-opener';

export function MobileApp() {
  const workbook = useMobileWorkbook();
  const { toasts, addToast, removeToast } = useToasts();
  const { isTablet } = useMobile();
  const deviceName = isTablet ? 'iPad' : 'iPhone';
  // A sheet covers the screen on an iPhone and floats on an iPad.
  const fullScreen = !isTablet;

  const display = useDisplayPreferences({
    view: {
      displayMode: workbook.displayMode,
      showDisplayMode: workbook.showDisplayMode,
      activeSheetIndex: workbook.sheetIndex,
      reload: async (index) => {
        await workbook.reload(index);
        return null;
      },
      // The viewer shows no unsaved-changes flag.
      refreshDirtyFlag: async () => {},
    },
    addToast,
    preferencesSavedMessage: 'Unit preferences applied for this session',
  });

  const [selectedCell, setSelectedCell] = useState<string | null>(null);
  const [pickError, setPickError] = useState<string | null>(null);
  const [warningsOpen, setWarningsOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [exportOutcome, setExportOutcome] = useState<ExportOutcome | null>(null);
  const [showBugDialog, setShowBugDialog] = useState(false);
  const [bugComment, setBugComment] = useState('');
  const [bugError, setBugError] = useState<string | null>(null);
  const [isSubmittingBug, setIsSubmittingBug] = useState(false);

  const { open } = workbook;
  const openFile = useCallback(
    async (path: string) => {
      setPickError(null);
      setSelectedCell(null);
      setWarningsOpen(true);
      await open(path);
    },
    [open]
  );

  // Workbooks sent from other apps (Messages, Mail, Files).
  useFileOpening({ onFileOpen: openFile });

  const exportToExcel = async () => {
    setExporting(true);
    try {
      setExportOutcome({ status: 'exported', file: await tauriApi.exportToExcelFolder() });
    } catch (err) {
      setExportOutcome({ status: 'failed', message: errorMessage(err) });
    } finally {
      setExporting(false);
    }
  };

  const handleReportBug = () => {
    setBugComment('');
    setBugError(null);
    setShowBugDialog(true);
  };

  const submitBugReport = async () => {
    try {
      setIsSubmittingBug(true);
      setBugError(null);
      const payload = await tauriApi.prepareBugReport(bugComment);
      await openExternal(bugReportMailto(payload));
      setShowBugDialog(false);
      setBugComment('');
    } catch (err) {
      console.error('Failed to prepare bug report:', err);
      setBugError(errorMessage(err) || 'Unable to prepare bug report. Please try again.');
    } finally {
      setIsSubmittingBug(false);
    }
  };

  const bugDialog = showBugDialog ? (
    <ReportBugDialog
      comment={bugComment}
      onCommentChange={setBugComment}
      onSubmit={submitBugReport}
      onClose={() => setShowBugDialog(false)}
      isSubmitting={isSubmittingBug}
      error={bugError}
    />
  ) : null;

  if (workbook.opening) {
    return (
      <div className="flex items-center justify-center h-screen bg-gray-50">
        <LoadingSpinner message="Loading spreadsheet..." size="large" fullScreen />
      </div>
    );
  }

  const openError = workbook.openError ?? pickError;
  if (openError) {
    return (
      <MobileOpenError
        message={openError}
        onRetry={() => {
          setPickError(null);
          workbook.close();
        }}
      />
    );
  }

  if (!workbook.path) {
    return (
      <>
        <MobileHome
          deviceName={deviceName}
          onOpen={openFile}
          onError={setPickError}
          onReportBug={handleReportBug}
        />
        {bugDialog}
      </>
    );
  }

  const warningCount = workbook.loadWarnings.length;
  const selectedCellData = selectedCell ? (workbook.cells.get(selectedCell) ?? null) : null;

  return (
    <ErrorBoundary>
      <div className="flex flex-col h-screen bg-white">
        <MobileToolbar
          fileName={workbook.name}
          sheetNames={workbook.sheetNames}
          currentSheetIndex={workbook.sheetIndex}
          onSheetChange={async (index) => {
            await workbook.changeSheet(index);
            setSelectedCell(null);
          }}
          displayMode={display.displayMode}
          onDisplayModeChange={display.changeDisplayMode}
          actions={[
            { label: 'Unit Preferences', onSelect: display.openPreferences },
            {
              label: exporting ? 'Exporting…' : 'Export to Excel',
              onSelect: exportToExcel,
              disabled: exporting,
            },
            ...(warningCount > 0
              ? [
                  {
                    label: `Load Warnings (${warningCount})`,
                    onSelect: () => setWarningsOpen(true),
                  },
                ]
              : []),
            { label: 'Report a Problem', onSelect: handleReportBug },
          ]}
        />

        <MobileGrid
          cells={workbook.cells}
          isLoading={workbook.cellsLoading}
          selectedCell={selectedCell}
          onCellSelect={setSelectedCell}
        />

        <MobileStatusBar selectedCell={selectedCell} selectedCellData={selectedCellData} />

        {warningsOpen && warningCount > 0 && (
          <MobileLoadWarningsSheet
            warnings={workbook.loadWarnings}
            fullScreen={fullScreen}
            onClose={() => setWarningsOpen(false)}
          />
        )}
        {display.isPreferencesOpen && (
          <MobileUnitPreferencesSheet
            sheetIndex={workbook.sheetIndex}
            fullScreen={fullScreen}
            onClose={display.closePreferences}
            onApplied={display.preferencesSaved}
          />
        )}
        {exportOutcome && (
          <MobileExportSheet
            outcome={exportOutcome}
            deviceName={deviceName}
            fullScreen={fullScreen}
            onClose={() => setExportOutcome(null)}
          />
        )}
        <MobileToasts toasts={toasts} onRemove={removeToast} />
        {bugDialog}
      </div>
    </ErrorBoundary>
  );
}
