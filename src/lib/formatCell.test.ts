import { describe, expect, it } from 'vitest';
import type { Cell } from '../types/workbook';
import { cellEditText, formatCellValue, inheritUnit } from './formatCell';

const num = (value: number, storageUnit = '', extra: Partial<Cell> = {}): Cell => ({
  value: { type: 'number', value },
  storageUnit,
  ...extra,
});

// These pin today's display rules so a refactor (or a move to the backend)
// cannot change them unnoticed.
describe('formatCellValue', () => {
  it('shows empty cells as nothing', () => {
    expect(formatCellValue({ value: { type: 'empty' }, storageUnit: '' })).toBe('');
  });

  it('shows text as is', () => {
    expect(formatCellValue({ value: { type: 'text', text: 'Revenue' }, storageUnit: '' })).toBe(
      'Revenue'
    );
  });

  it('prefixes errors with #ERROR', () => {
    expect(
      formatCellValue({ value: { type: 'error', message: 'Division by zero' }, storageUnit: '' })
    ).toBe('#ERROR: Division by zero');
  });

  it('shows a plain number without a unit', () => {
    expect(formatCellValue(num(42))).toBe('42');
    expect(formatCellValue(num(0.1 + 0.2))).toBe('0.30000000000000004');
    expect(formatCellValue(num(1e21))).toBe('1e+21');
  });

  it('appends the storage unit', () => {
    expect(formatCellValue(num(100, 'm'))).toBe('100 m');
    expect(formatCellValue(num(72000, 'USD/month'))).toBe('72000 USD/month');
  });

  it('prefers the display unit when there is one', () => {
    expect(formatCellValue(num(3.28084, 'm', { displayUnit: 'ft' }))).toBe('3.28084 ft');
  });

  it('formats currencies with separators and two decimals', () => {
    expect(formatCellValue(num(1234.5, 'USD'))).toBe('1,234.50 USD');
    expect(formatCellValue(num(1234567.891, 'EUR'))).toBe('1,234,567.89 EUR');
    expect(formatCellValue(num(-5, 'GBP'))).toBe('-5.00 GBP');
    expect(formatCellValue(num(10, '$'))).toBe('10.00 $');
    expect(formatCellValue(num(10, '€'))).toBe('10.00 €');
    expect(formatCellValue(num(10, '£'))).toBe('10.00 £');
  });

  it('uses the display unit to decide whether a value is a currency', () => {
    expect(formatCellValue(num(1000, 'm', { displayUnit: 'USD' }))).toBe('1,000.00 USD');
    expect(formatCellValue(num(1000, 'USD', { displayUnit: 'JPY' }))).toBe('1000 JPY');
  });

  it('does not treat compound money units as currency', () => {
    expect(formatCellValue(num(1234.5, 'USD/hr'))).toBe('1234.5 USD/hr');
  });

  it('shows percentages as fractions times 100 with two decimals', () => {
    expect(formatCellValue(num(0.15, '%'))).toBe('15.00%');
    expect(formatCellValue(num(0.125, '%'))).toBe('12.50%');
    expect(formatCellValue(num(1, '%'))).toBe('100.00%');
  });

  it('formats a cell with a unit warning like any other (the warning is shown separately)', () => {
    expect(formatCellValue(num(15, 'm', { warning: 'Incompatible units: m + s' }))).toBe('15 m');
  });
});

describe('cellEditText', () => {
  it('is empty for a missing or empty cell', () => {
    expect(cellEditText(undefined)).toBe('');
    expect(cellEditText({ value: { type: 'empty' }, storageUnit: '' })).toBe('');
  });

  it('prefers the formula', () => {
    expect(cellEditText(num(300, 'm', { formula: '=A1 + A2' }))).toBe('=A1 + A2');
  });

  it('gives text as is', () => {
    expect(cellEditText({ value: { type: 'text', text: 'abc' }, storageUnit: '' })).toBe('abc');
  });

  it('gives the number with its storage unit, not the display unit', () => {
    expect(cellEditText(num(100, 'm', { displayUnit: 'ft' }))).toBe('100 m');
    expect(cellEditText(num(1234.5, 'USD'))).toBe('1234.5 USD');
    expect(cellEditText(num(7))).toBe('7');
  });

  it('gives percentages times 100 with a % sign (no rounding)', () => {
    expect(cellEditText(num(0.15, '%'))).toBe('15%');
    // Pinned as it is today: the multiplication is not rounded.
    expect(cellEditText(num(0.07, '%'))).toBe('7.000000000000001%');
  });

  it('is empty for an error without a formula', () => {
    expect(cellEditText({ value: { type: 'error', message: 'x' }, storageUnit: '' })).toBe('');
  });
});

describe('inheritUnit', () => {
  it('appends the previous unit to a bare number', () => {
    expect(inheritUnit('42', 'm')).toBe('42 m');
    expect(inheritUnit('-3.5', 'USD')).toBe('-3.5 USD');
    expect(inheritUnit('  7  ', 'kg')).toBe('7 kg');
    expect(inheritUnit('5.', 'm')).toBe('5. m');
  });

  it('leaves formulas, empty input and input with a unit alone', () => {
    expect(inheritUnit('=A1*2', 'm')).toBe('=A1*2');
    expect(inheritUnit('', 'm')).toBe('');
    expect(inheritUnit('42 ft', 'm')).toBe('42 ft');
    expect(inheritUnit('abc', 'm')).toBe('abc');
  });

  it('does nothing without a previous unit', () => {
    expect(inheritUnit('42', null)).toBe('42');
    expect(inheritUnit('42', '')).toBe('42');
  });

  it('only treats digits with an optional sign and point as a bare number', () => {
    // Pinned as it is today: these keep no unit.
    expect(inheritUnit('.5', 'm')).toBe('.5');
    expect(inheritUnit('1e3', 'm')).toBe('1e3');
    expect(inheritUnit('1,000', 'm')).toBe('1,000');
  });
});
