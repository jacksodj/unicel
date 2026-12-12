// The frontend's cell model. `src/api/cells.ts` converts the backend's wire
// format (`CellData`) into it.

/** A cell's value: exactly one of five kinds, each with only its own fields. */
export type CellValue =
  | { type: 'empty' }
  | { type: 'number'; value: number }
  | { type: 'text'; text: string }
  | { type: 'error'; message: string }
  | { type: 'boolean'; value: boolean };

export interface Cell {
  value: CellValue;
  /** The unit the value is stored in (what the user entered); '' for none. */
  storageUnit: string;
  /** The unit to show in the current display mode, when it differs. */
  displayUnit?: string;
  formula?: string;
  /** A soft unit warning (the value still calculated). */
  warning?: string;
  /** What the grid shows for the cell, computed by the backend (`core::display`). */
  displayText: string;
  /** What an editor starts with, computed by the backend (`core::display`). */
  editText: string;
}

export interface CellAddress {
  col: string; // Column letter (A, B, C, ...)
  row: number; // Row number (1, 2, 3, ...)
}

/** The display mode, as the backend names it (declared with the command DTOs). */
export type { DisplayMode } from '../api/dtos';
