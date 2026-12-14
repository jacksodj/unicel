/**
 * The workbook the mobile viewer shows: opening it, the sheet shown and its
 * cells, the display mode, and what the load could not read.
 *
 * Cells come from the backend with their display text already computed in
 * the workbook's display mode and unit preferences; `reload` fetches them
 * again after either changes. Only the latest fetch is shown, so a slow
 * answer for a sheet the user has left never replaces the current one.
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import { tauriApi } from '../api/tauri';
import { toCell } from '../api/cells';
import { errorMessage } from '../api/errors';
import type { DisplayMode, LoadWarning } from '../api/dtos';
import type { Cell } from '../types/workbook';

export interface MobileWorkbook {
  /** The open file, or null on the start screen. */
  path: string | null;
  name: string;
  sheetNames: string[];
  sheetIndex: number;
  displayMode: DisplayMode;
  /** Show a display mode before the backend has switched to it. */
  showDisplayMode: (mode: DisplayMode) => void;
  cells: Map<string, Cell>;
  cellsLoading: boolean;
  /** Opening a file. */
  opening: boolean;
  /** Why the last open failed, or null. */
  openError: string | null;
  /** What the last load could not read as written (`get_load_warnings`). */
  loadWarnings: LoadWarning[];
  open: (path: string) => Promise<void>;
  /** Fetch the cells of a sheet (default: the one shown) again. */
  reload: (sheetIndex?: number) => Promise<void>;
  changeSheet: (index: number) => Promise<void>;
  /** Back to the start screen. */
  close: () => void;
}

export function useMobileWorkbook(): MobileWorkbook {
  const [path, setPath] = useState<string | null>(null);
  const [name, setName] = useState('Untitled');
  const [sheetNames, setSheetNames] = useState<string[]>([]);
  const [sheetIndex, setSheetIndex] = useState(0);
  const [displayMode, setDisplayMode] = useState<DisplayMode>('AsEntered');
  const [cells, setCells] = useState<Map<string, Cell>>(new Map());
  const [cellsLoading, setCellsLoading] = useState(false);
  const [opening, setOpening] = useState(false);
  const [openError, setOpenError] = useState<string | null>(null);
  const [loadWarnings, setLoadWarnings] = useState<LoadWarning[]>([]);
  // Counts opens, so opening the same file again shows it afresh.
  const [opened, setOpened] = useState(0);
  const latestFetch = useRef(0);
  const shownSheet = useRef(0);
  shownSheet.current = sheetIndex;

  const reload = useCallback(async (index?: number) => {
    const fetch = ++latestFetch.current;
    setCellsLoading(true);
    try {
      const data = await tauriApi.getSheetCells(index ?? shownSheet.current);
      if (fetch !== latestFetch.current) return;
      setCells(new Map(data.map(([address, cell]) => [address, toCell(cell)])));
    } catch (err) {
      console.error('Failed to load cells:', errorMessage(err));
    } finally {
      if (fetch === latestFetch.current) setCellsLoading(false);
    }
  }, []);

  const open = useCallback(async (requested: string) => {
    try {
      setOpening(true);
      setOpenError(null);
      // On iOS the backend copies a file from elsewhere into the app's folder.
      await tauriApi.loadWorkbook(requested);
      const file = (await tauriApi.getCurrentFile()) ?? requested;
      const info = await tauriApi.getWorkbookInfo();
      const mode = await tauriApi.getDisplayMode();
      let warnings: LoadWarning[] = [];
      try {
        warnings = await tauriApi.getLoadWarnings();
      } catch (err) {
        console.error('Failed to read load warnings:', errorMessage(err));
      }
      setName(info.name || 'Untitled');
      setSheetNames(info.sheet_names);
      setSheetIndex(info.active_sheet_index);
      setDisplayMode(mode);
      setLoadWarnings(warnings);
      setPath(file);
      setOpened((count) => count + 1);
    } catch (err) {
      console.error('Failed to load workbook:', errorMessage(err));
      setOpenError(errorMessage(err));
    } finally {
      setOpening(false);
    }
  }, []);

  const changeSheet = useCallback(
    async (index: number) => {
      if (index < 0 || index >= sheetNames.length) return;
      try {
        await tauriApi.setActiveSheet(index);
        setSheetIndex(index);
      } catch (err) {
        console.error('Failed to change sheet:', errorMessage(err));
      }
    },
    [sheetNames.length]
  );

  const close = useCallback(() => {
    setOpenError(null);
    setPath(null);
    setLoadWarnings([]);
  }, []);

  // Show the cells of the sheet in view whenever the file or the sheet changes.
  useEffect(() => {
    if (path) reload(sheetIndex);
  }, [path, opened, sheetIndex, reload]);

  return {
    path,
    name,
    sheetNames,
    sheetIndex,
    displayMode,
    showDisplayMode: setDisplayMode,
    cells,
    cellsLoading,
    opening,
    openError,
    loadWarnings,
    open,
    reload,
    changeSheet,
    close,
  };
}
