// How the grid shows a cell, how the editor pre-fills it, and how a bare
// number typed into a cell inherits that cell's unit.
//
// These rules duplicate knowledge the backend also has (units, currency,
// percent); see docs/ARCHITECTURE_REVIEW.md ("The frontend re-implements
// display rules"). They are pure so they can be pinned by tests until the
// backend sends display text.

import type { Cell } from '../types/workbook';

/** Units shown as money: thousands separators and two decimals. */
export const CURRENCY_UNITS: readonly string[] = ['USD', 'EUR', 'GBP', '$', '€', '£'];

/** The text the grid shows for a cell. */
export function formatCellValue(cell: Cell): string {
  const { value } = cell;
  switch (value.type) {
    case 'empty':
      return '';
    case 'error':
      return `#ERROR: ${value.message}`;
    case 'text':
      return value.text;
    case 'number': {
      const unit = cell.displayUnit || cell.storageUnit;

      // Percentages are stored as fractions: 0.15 -> "15.00%"
      if (unit === '%') {
        return `${(value.value * 100).toFixed(2)}%`;
      }

      const formattedNumber = CURRENCY_UNITS.includes(unit)
        ? value.value.toLocaleString('en-US', {
            minimumFractionDigits: 2,
            maximumFractionDigits: 2,
          })
        : value.value.toString();

      return unit ? `${formattedNumber} ${unit}` : formattedNumber;
    }
  }
}

/**
 * The text the formula bar and the in-cell editor start with: the formula if
 * there is one, otherwise the stored value with its storage unit (a percent
 * as "15%"). Empty and error cells without a formula give ''.
 */
export function cellEditText(cell: Cell | undefined): string {
  if (!cell) return '';
  if (cell.formula) return cell.formula;
  const { value } = cell;
  if (value.type === 'text') return value.text;
  if (value.type === 'number') {
    const unit = cell.storageUnit;
    if (unit === '%') return `${value.value * 100}%`;
    return unit ? `${value.value} ${unit}` : `${value.value}`;
  }
  return '';
}

/**
 * When the user types a bare number into a cell that had a unit, keep the
 * unit: "42" in a cell that held "10 m" becomes "42 m". Formulas, empty input
 * and input that already has a unit pass through unchanged.
 */
export function inheritUnit(input: string, previousUnit: string | null): string {
  if (!input || input.startsWith('=') || !previousUnit) return input;
  const trimmed = input.trim();
  return /^-?\d+\.?\d*$/.test(trimmed) ? `${trimmed} ${previousUnit}` : input;
}
