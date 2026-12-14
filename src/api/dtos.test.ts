// The hand-written DTO types in `./dtos` against the checked-in contract
// `./dto-contract.json`, which `crates/unicel-app/tests/dto_contract.rs` checks
// against the Rust structs.
//
// Each sample below `satisfies` its interface, so `tsc` rejects a sample
// with a field the interface lacks or without one it requires; the test
// then compares each sample's keys with the fixture. A field added on one
// side only therefore fails `tsc`, this test, or the Rust test.
import { describe, expect, it } from 'vitest';
import contractText from './dto-contract.json?raw';
import type {
  BugReportPayload,
  CellData,
  CellValueData,
  CommandErrorData,
  DisplayMode,
  ErrorKind,
  ExportedFile,
  HistoryState,
  LoadWarning,
  MetricSystem,
  NamedRangeInfo,
  UnitGroup,
  UnitOption,
  UnitPreferences,
  UnitSystem,
  WorkbookInfo,
} from './dtos';

interface Contract {
  structs: Record<string, string[]>;
  enums: Record<string, string[]>;
}

const contract = JSON.parse(contractText) as Contract;

const unitOption = { symbol: 'm', label: 'Meter (m)', system: 'metric' } satisfies UnitOption;

/** One sample of each struct, named as in the fixture. */
const structSamples: Record<string, object> = {
  WorkbookInfo: {
    name: 'Book',
    sheet_names: ['Sheet1'],
    active_sheet_index: 0,
    is_dirty: false,
  } satisfies WorkbookInfo,
  CellData: {
    value: { type: 'Empty' },
    storage_unit: '',
    display_unit: null,
    formula: null,
    warning: null,
    display_text: '',
    edit_text: '',
  } satisfies CellData,
  'CellValueData.Empty': { type: 'Empty' } satisfies CellValueData,
  'CellValueData.Number': { type: 'Number', value: 1 } satisfies CellValueData,
  'CellValueData.Text': { type: 'Text', text: 't' } satisfies CellValueData,
  'CellValueData.Error': { type: 'Error', message: 'e' } satisfies CellValueData,
  'CellValueData.Boolean': { type: 'Boolean', value: true } satisfies CellValueData,
  UnitPreferences: {
    metric_system: 'MKS',
    metric_length: 'm',
    metric_mass: 'kg',
    metric_time: 's',
    imperial_length: 'ft',
    imperial_mass: 'lb',
    imperial_time: 's',
    digital_storage_unit: 'GB',
    time_rate_unit: 'hr',
    currency: 'USD',
    currency_rates: {},
    metric_temperature: 'C',
    imperial_temperature: 'F',
  } satisfies UnitPreferences,
  UnitOption: unitOption,
  UnitGroup: { dimension: 'Length', units: [unitOption] } satisfies UnitGroup,
  NamedRangeInfo: { name: 'price', sheet_index: 0, cell_address: 'A1' } satisfies NamedRangeInfo,
  HistoryState: {
    can_undo: false,
    can_redo: false,
    undo_label: null,
    redo_label: null,
  } satisfies HistoryState,
  LoadWarning: { sheet: null, cell: null, message: 'm' } satisfies LoadWarning,
  CommandError: { kind: 'io', message: 'File not found' } satisfies CommandErrorData,
  BugReportPayload: { recipient: 'r', subject: 's', body: 'b' } satisfies BugReportPayload,
  ExportedFile: { path: '/Exports/B.xlsx', file_name: 'B.xlsx' } satisfies ExportedFile,
};

/**
 * Every member of a string union, as a list. The second type parameter
 * fails to compile when the list misses a member of the union.
 */
function allOf<T extends string>() {
  return <const L extends readonly T[]>(
    list: L & ([Exclude<T, L[number]>] extends [never] ? unknown : 'missing a member')
  ): readonly string[] => list;
}

const enumSamples: Record<string, readonly string[]> = {
  ErrorKind: allOf<ErrorKind>()([
    'no_workbook',
    'invalid_address',
    'invalid_input',
    'circular_reference',
    'name_exists',
    'name_not_found',
    'sheet_exists',
    'sheet_not_found',
    'io',
    'file_format',
    'export',
    'internal',
  ]),
  DisplayPreference: allOf<DisplayMode>()(['AsEntered', 'Metric', 'Imperial']),
  MetricSystem: allOf<MetricSystem>()(['CGS', 'MKS']),
  UnitSystem: allOf<UnitSystem>()(['metric', 'imperial']),
  CellValueData: allOf<CellValueData['type']>()(['Empty', 'Number', 'Text', 'Error', 'Boolean']),
};

const UPDATE_HINT =
  'Update the TypeScript type in src/api/dtos.ts (and its sample in src/api/dtos.test.ts) ' +
  'to match src/api/dto-contract.json, which the Rust test crates/unicel-app/tests/dto_contract.rs ' +
  'keeps equal to the Rust DTOs. If the TypeScript side is right, the Rust DTO must change ' +
  'first (then rerun that test with UPDATE_DTO_CONTRACT=1).';

function difference(name: string, typescript: readonly string[], fixture: readonly string[]) {
  const onlyTs = typescript.filter((k) => !fixture.includes(k));
  const onlyFixture = fixture.filter((k) => !typescript.includes(k));
  if (onlyTs.length === 0 && onlyFixture.length === 0) return null;
  return (
    `${name}: only in TypeScript ${JSON.stringify(onlyTs)}, ` +
    `only in the fixture ${JSON.stringify(onlyFixture)}`
  );
}

describe('the DTO contract', () => {
  it('names the same structs and enums as the TypeScript samples', () => {
    expect(Object.keys(contract.structs).sort()).toEqual(Object.keys(structSamples).sort());
    expect(Object.keys(contract.enums).sort()).toEqual(Object.keys(enumSamples).sort());
  });

  it('has the same fields in every TypeScript DTO type as in Rust', () => {
    const problems = Object.entries(structSamples)
      .map(([name, sample]) => difference(name, Object.keys(sample), contract.structs[name] ?? []))
      .filter((line) => line !== null);
    expect(problems, `${problems.join('\n')}\n${UPDATE_HINT}`).toEqual([]);
  });

  it('has the same strings in every TypeScript union as in Rust', () => {
    const problems = Object.entries(enumSamples)
      .map(([name, values]) => difference(name, values, contract.enums[name] ?? []))
      .filter((line) => line !== null);
    expect(problems, `${problems.join('\n')}\n${UPDATE_HINT}`).toEqual([]);
  });
});
