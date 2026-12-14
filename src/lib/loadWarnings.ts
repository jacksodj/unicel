import type { LoadWarning } from '../api/tauri';

/** Where a load warning applies: "Sheet1!B2", "Sheet1", or '' for the whole workbook. */
export function warningLocation(warning: LoadWarning): string {
  if (warning.sheet && warning.cell) return `${warning.sheet}!${warning.cell}`;
  if (warning.sheet) return warning.sheet;
  if (warning.cell) return warning.cell;
  return '';
}

/** The heading of the load warnings list (desktop dialog and mobile sheet). */
export const LOAD_WARNINGS_TITLE = 'Some of this file could not be loaded';

/** "One item was ..." / "3 items were ... skipped or changed while loading." */
export function loadWarningsSummary(count: number): string {
  return `${count === 1 ? 'One item was' : `${count} items were`} skipped or changed while loading.`;
}
