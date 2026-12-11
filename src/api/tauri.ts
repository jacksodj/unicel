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

export interface NamedRangeInfo {
  name: string;
  sheet_index: number;
  cell_address: string;
}

/** Something in a loaded file that could not be read as written (`formats::json::LoadWarning`). */
export interface LoadWarning {
  /** The sheet concerned, as named in the file. */
  sheet: string | null;
  /** The cell concerned, as written in the file. */
  cell: string | null;
  message: string;
}

// Tauri command wrappers
export const tauriApi = {
  // Workbook operations
  async createWorkbook(name: string): Promise<void> {
    return invoke('create_workbook', { name });
  },

  async getWorkbookInfo(): Promise<WorkbookInfo> {
    return invoke('get_workbook_info');
  },

  async getSheetCells(): Promise<Array<[string, CellData]>> {
    return invoke('get_sheet_cells');
  },

  async setCell(address: string, value: string): Promise<CellData> {
    return invoke('set_cell', { address, value });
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

  async getBaseUnitsInUse(): Promise<string[]> {
    return invoke('get_base_units_in_use');
  },

  async getCellsWithBaseUnit(baseUnit: string): Promise<string[]> {
    return invoke('get_cells_with_base_unit', { baseUnit });
  },

  async exportDebugToClipboard(): Promise<void> {
    return invoke('export_debug_to_clipboard', {
      frontendVersion: __APP_VERSION__,
      frontendCommit: __GIT_COMMIT__,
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

  // Column and row sizing
  async setColumnWidth(col: string, width: number): Promise<void> {
    return invoke('set_column_width', { col, width });
  },

  async setRowHeight(row: number, height: number): Promise<void> {
    return invoke('set_row_height', { row, height });
  },

  async getAllColumnWidths(): Promise<Record<string, number>> {
    return invoke('get_all_column_widths');
  },

  async getAllRowHeights(): Promise<Record<number, number>> {
    return invoke('get_all_row_heights');
  },

  // Insert and delete operations
  async insertColumnBefore(col: string): Promise<void> {
    return invoke('insert_column_before', { col });
  },

  async insertColumnAfter(col: string): Promise<void> {
    return invoke('insert_column_after', { col });
  },

  async insertRowBefore(row: number): Promise<void> {
    return invoke('insert_row_before', { row });
  },

  async insertRowAfter(row: number): Promise<void> {
    return invoke('insert_row_after', { row });
  },

  async deleteColumn(col: string): Promise<void> {
    return invoke('delete_column', { col });
  },

  async deleteRow(row: number): Promise<void> {
    return invoke('delete_row', { row });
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
