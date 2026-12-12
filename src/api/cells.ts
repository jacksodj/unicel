// The cell wire format sent by the backend, and its conversion to the
// frontend cell model.
//
// The wire types mirror `CellData` / `CellValueData` in
// `src-tauri/src/commands/workbook.rs` exactly: `Option<String>` arrives as
// `null`, and the value is tagged with `type` in PascalCase.

import type { Cell, CellValue } from '../types/workbook';

export type CellValueData =
  | { type: 'Empty' }
  | { type: 'Number'; value: number }
  | { type: 'Text'; text: string }
  | { type: 'Error'; message: string };

export interface CellData {
  value: CellValueData;
  storage_unit: string;
  display_unit: string | null;
  formula: string | null;
  warning: string | null;
  /** What the grid shows (value, in the unit shown, with that unit). */
  display_text: string;
  /** What an editor starts with (the formula, or the value with its storage unit). */
  edit_text: string;
}

function toCellValue(data: CellValueData): CellValue {
  switch (data.type) {
    case 'Empty':
      return { type: 'empty' };
    case 'Number':
      return { type: 'number', value: data.value };
    case 'Text':
      return { type: 'text', text: data.text };
    case 'Error':
      return { type: 'error', message: data.message };
  }
}

/** Convert a backend `CellData` to the frontend `Cell`. Absent optionals become `undefined`. */
export function toCell(data: CellData): Cell {
  return {
    value: toCellValue(data.value),
    storageUnit: data.storage_unit,
    displayUnit: data.display_unit ?? undefined,
    formula: data.formula ?? undefined,
    warning: data.warning ?? undefined,
    displayText: data.display_text,
    editText: data.edit_text,
  };
}
