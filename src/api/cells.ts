// The cell wire format sent by the backend, and its conversion to the
// frontend cell model.
//
// The wire types (`CellData`, `CellValueData`) are declared in `./dtos`
// with the other command DTOs.

import type { Cell, CellValue } from '../types/workbook';
import type { CellData, CellValueData } from './dtos';

export type { CellData, CellValueData } from './dtos';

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
    case 'Boolean':
      return { type: 'boolean', value: data.value };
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
