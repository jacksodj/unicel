// Tauri API bindings

import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';

import type { DisplayMode } from '../types/workbook';
import type { CellData } from './cells';

export type { CellData, CellValueData } from './cells';

// Types matching the Rust DTOs in src-tauri/src/commands and src-tauri/src/core/settings.rs
export interface WorkbookInfo {
  name: string;
  sheet_names: string[];
  active_sheet_index: number;
  is_dirty: boolean;
}

export interface UnitPreferences {
  metric_system: 'CGS' | 'MKS';
  metric_length: string;
  metric_mass: string;
  metric_time: string;
  imperial_length: string;
  imperial_mass: string;
  imperial_time: string;
  digital_storage_unit: string;
  time_rate_unit: string;
  currency: string;
  currency_rates: Record<string, number>;
  metric_temperature: string;
  imperial_temperature: string;
}

/** A unit the preferences can choose (`core::display::UnitOption`). */
export interface UnitOption {
  symbol: string;
  label: string;
  /** The system it belongs to; null for units both use (time, bytes). */
  system: 'metric' | 'imperial' | null;
}

/** The units of one dimension (`core::display::UnitGroup`). */
export interface UnitGroup {
  dimension: string;
  units: UnitOption[];
}

export interface NamedRangeInfo {
  name: string;
  sheet_index: number;
  cell_address: string;
}

/** What Undo and Redo would do (`commands::HistoryState`). */
export interface HistoryState {
  can_undo: boolean;
  can_redo: boolean;
  /** The step Undo would undo ("Edit B3"), if any. */
  undo_label: string | null;
  /** The step Redo would redo, if any. */
  redo_label: string | null;
}

/** Something in a loaded file that could not be read as written (`formats::json::LoadWarning`). */
export interface LoadWarning {
  /** The sheet concerned, as named in the file. */
  sheet: string | null;
  /** The cell concerned, as written in the file. */
  cell: string | null;
  message: string;
}

// Tauri command wrappers.
//
// Commands that act on cells, structure or sizes take the sheet to act on
// (`sheetIndex`); the frontend always passes the sheet it shows.
export const tauriApi = {
  // Workbook operations
  async createWorkbook(name: string): Promise<void> {
    return invoke('create_workbook', { name });
  },

  async getWorkbookInfo(): Promise<WorkbookInfo> {
    return invoke('get_workbook_info');
  },

  async getSheetCells(sheetIndex: number): Promise<Array<[string, CellData]>> {
    return invoke('get_sheet_cells', { sheetIndex });
  },

  /**
   * Set a cell from typed text. With `keepUnit` (the default) a bare number
   * typed over a number with a unit keeps that unit; the backend decides.
   */
  async setCell(
    address: string,
    value: string,
    sheetIndex: number,
    keepUnit = true
  ): Promise<CellData> {
    return invoke('set_cell', { address, value, sheetIndex, keepUnit });
  },

  async saveWorkbook(path: string): Promise<void> {
    return invoke('save_workbook', { path });
  },

  async loadWorkbook(path: string): Promise<void> {
    return invoke('load_workbook', { path });
  },

  /** What the last load could not read as written. Empty after a clean load. */
  async getLoadWarnings(): Promise<LoadWarning[]> {
    return invoke('get_load_warnings');
  },

  async getCurrentFile(): Promise<string | null> {
    return invoke('get_current_file');
  },

  async getRecentFiles(): Promise<string[]> {
    return invoke('get_recent_files');
  },

  /** The display mode stored with the open workbook. */
  async getDisplayMode(): Promise<DisplayMode> {
    return invoke('get_display_mode');
  },

  async setDisplayMode(mode: DisplayMode): Promise<void> {
    return invoke('set_display_mode', { mode });
  },

  async getUnitPreferences(): Promise<UnitPreferences> {
    return invoke('get_unit_preferences');
  },

  async updateUnitPreferences(preferences: UnitPreferences): Promise<void> {
    return invoke('update_unit_preferences', { preferences });
  },

  /** Choose CGS or MKS; the backend sets the metric length and mass units to match. */
  async setMetricSystem(system: 'CGS' | 'MKS'): Promise<void> {
    return invoke('set_metric_system', { system });
  },

  /** The unit library's units, grouped by dimension, with labels. */
  async listUnits(): Promise<UnitGroup[]> {
    return invoke('list_units');
  },

  async getBaseUnitsInUse(sheetIndex: number): Promise<string[]> {
    return invoke('get_base_units_in_use', { sheetIndex });
  },

  async getCellsWithBaseUnit(baseUnit: string, sheetIndex: number): Promise<string[]> {
    return invoke('get_cells_with_base_unit', { baseUnit, sheetIndex });
  },

  async exportDebugToClipboard(sheetIndex: number): Promise<void> {
    return invoke('export_debug_to_clipboard', {
      frontendVersion: __APP_VERSION__,
      frontendCommit: __GIT_COMMIT__,
      sheetIndex,
    });
  },

  async exportToExcel(path: string): Promise<void> {
    return invoke('export_to_excel', { path });
  },

  async getExampleWorkbookPath(filename: string): Promise<string> {
    return invoke('get_example_workbook_path', { filename });
  },

  async listExampleWorkbooks(): Promise<Array<[string, string]>> {
    return invoke('list_example_workbooks');
  },

  async setActiveSheet(index: number): Promise<void> {
    return invoke('set_active_sheet', { index });
  },

  async addSheet(): Promise<number> {
    return invoke('add_sheet');
  },

  async renameSheet(index: number, newName: string): Promise<void> {
    return invoke('rename_sheet', { index, newName });
  },

  async deleteSheet(index: number): Promise<void> {
    return invoke('delete_sheet', { index });
  },

  async sheetHasData(index: number): Promise<boolean> {
    return invoke('sheet_has_data', { index });
  },

  // Named ranges
  async listNamedRanges(): Promise<NamedRangeInfo[]> {
    return invoke('list_named_ranges');
  },

  async createNamedRange(name: string, sheetIndex: number, cellAddress: string): Promise<void> {
    return invoke('create_named_range', { name, sheetIndex, cellAddress });
  },

  /** Rename atomically; fails (leaving the old name) if the new name is invalid or taken. */
  async renameNamedRange(oldName: string, newName: string): Promise<void> {
    return invoke('rename_named_range', { oldName, newName });
  },

  async deleteNamedRange(name: string): Promise<void> {
    return invoke('delete_named_range', { name });
  },

  async getNamedRangeForCell(sheetIndex: number, cellAddress: string): Promise<string | null> {
    return invoke('get_named_range_for_cell', { sheetIndex, cellAddress });
  },

  // Undo and redo. Every change to the workbook's content, structure, sizes
  // or preferences is one step; loading or creating a workbook clears them.

  /** Undo the latest change; resolves to its label ("Edit B3"). */
  async undo(): Promise<string> {
    return invoke('undo');
  },

  /** Redo the latest undone change; resolves to its label. */
  async redo(): Promise<string> {
    return invoke('redo');
  },

  async getHistoryState(): Promise<HistoryState> {
    return invoke('get_history_state');
  },

  // Column and row sizing
  async setColumnWidth(col: string, width: number, sheetIndex: number): Promise<void> {
    return invoke('set_column_width', { col, width, sheetIndex });
  },

  async setRowHeight(row: number, height: number, sheetIndex: number): Promise<void> {
    return invoke('set_row_height', { row, height, sheetIndex });
  },

  async getAllColumnWidths(sheetIndex: number): Promise<Record<string, number>> {
    return invoke('get_all_column_widths', { sheetIndex });
  },

  async getAllRowHeights(sheetIndex: number): Promise<Record<number, number>> {
    return invoke('get_all_row_heights', { sheetIndex });
  },

  // Insert and delete operations
  async insertColumnBefore(col: string, sheetIndex: number): Promise<void> {
    return invoke('insert_column_before', { col, sheetIndex });
  },

  async insertColumnAfter(col: string, sheetIndex: number): Promise<void> {
    return invoke('insert_column_after', { col, sheetIndex });
  },

  async insertRowBefore(row: number, sheetIndex: number): Promise<void> {
    return invoke('insert_row_before', { row, sheetIndex });
  },

  async insertRowAfter(row: number, sheetIndex: number): Promise<void> {
    return invoke('insert_row_after', { row, sheetIndex });
  },

  async deleteColumn(col: string, sheetIndex: number): Promise<void> {
    return invoke('delete_column', { col, sheetIndex });
  },

  async deleteRow(row: number, sheetIndex: number): Promise<void> {
    return invoke('delete_row', { row, sheetIndex });
  },

  // File dialogs
  async openFileDialog(): Promise<string | null> {
    const selected = await open({
      multiple: false,
      filters: [
        {
          name: 'Unicel Workbook',
          extensions: ['usheet'],
        },
        {
          name: 'All Files',
          extensions: ['*'],
        },
      ],
    });

    if (selected && typeof selected === 'string') {
      return selected;
    }
    return null;
  },

  async saveFileDialog(defaultPath?: string): Promise<string | null> {
    const path = await save({
      defaultPath,
      filters: [
        {
          name: 'Unicel Workbook',
          extensions: ['usheet'],
        },
      ],
    });

    return path;
  },

  async saveExcelFileDialog(defaultPath?: string): Promise<string | null> {
    const path = await save({
      defaultPath,
      filters: [
        {
          name: 'Excel Workbook',
          extensions: ['xlsx'],
        },
      ],
    });

    return path;
  },
};
