import { describe, expect, it } from 'vitest';
import { toCell, type CellData } from './cells';

function wire(overrides: Partial<CellData>): CellData {
  return {
    value: { type: 'Empty' },
    storage_unit: '',
    display_unit: null,
    formula: null,
    warning: null,
    display_text: '',
    edit_text: '',
    ...overrides,
  };
}

describe('toCell', () => {
  it('converts each value kind', () => {
    expect(toCell(wire({ value: { type: 'Empty' } })).value).toEqual({ type: 'empty' });
    expect(toCell(wire({ value: { type: 'Number', value: 12.5 } })).value).toEqual({
      type: 'number',
      value: 12.5,
    });
    expect(toCell(wire({ value: { type: 'Text', text: 'hello' } })).value).toEqual({
      type: 'text',
      text: 'hello',
    });
    expect(toCell(wire({ value: { type: 'Error', message: 'Division by zero' } })).value).toEqual({
      type: 'error',
      message: 'Division by zero',
    });
    expect(toCell(wire({ value: { type: 'Boolean', value: false } })).value).toEqual({
      type: 'boolean',
      value: false,
    });
  });

  it('maps the unit, formula and warning fields', () => {
    const cell = toCell(
      wire({
        value: { type: 'Number', value: 100 },
        storage_unit: 'm',
        display_unit: 'ft',
        formula: '=A1*2',
        warning: 'Incompatible units: m + s',
        display_text: '328.084 ft',
        edit_text: '=A1*2',
      })
    );
    expect(cell).toEqual({
      value: { type: 'number', value: 100 },
      storageUnit: 'm',
      displayUnit: 'ft',
      formula: '=A1*2',
      warning: 'Incompatible units: m + s',
      displayText: '328.084 ft',
      editText: '=A1*2',
    });
  });

  it('turns null optionals (serde None) into undefined', () => {
    const cell = toCell(wire({ value: { type: 'Number', value: 1 } }));
    expect(cell.displayUnit).toBeUndefined();
    expect(cell.formula).toBeUndefined();
    expect(cell.warning).toBeUndefined();
  });

  it('accepts the exact JSON the backend sends', () => {
    const json =
      '{"value":{"type":"Number","value":0.15},"storage_unit":"%","display_unit":null,"formula":null,"warning":null,"display_text":"15.00%","edit_text":"15%"}';
    expect(toCell(JSON.parse(json) as CellData)).toEqual({
      value: { type: 'number', value: 0.15 },
      storageUnit: '%',
      displayUnit: undefined,
      formula: undefined,
      warning: undefined,
      displayText: '15.00%',
      editText: '15%',
    });
  });
});
