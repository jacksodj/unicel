import type { LoadWarning } from '../api/tauri';

/** Where a load warning applies: "Sheet1!B2", "Sheet1", or '' for the whole workbook. */
export function warningLocation(warning: LoadWarning): string {
  if (warning.sheet && warning.cell) return `${warning.sheet}!${warning.cell}`;
  if (warning.sheet) return warning.sheet;
  if (warning.cell) return warning.cell;
  return '';
}
