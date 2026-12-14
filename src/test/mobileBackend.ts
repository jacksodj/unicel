// A stand-in for the Rust commands the mobile viewer uses, for the tests
// of `components/mobile`. Each test file mocks `@tauri-apps/api/core` with
// a hoisted `invoke` mock and points it at `backend.handle`.
import type { Mock } from 'vitest';
import type { CellData, LoadWarning, UnitGroup, UnitPreferences } from '../api/dtos';

export function cell(displayText: string, extra: Partial<CellData> = {}): CellData {
  return {
    value: { type: 'Number', value: 1 },
    storage_unit: 'm',
    display_unit: null,
    formula: null,
    warning: null,
    display_text: displayText,
    edit_text: displayText,
    ...extra,
  };
}

export const UNIT_GROUPS: UnitGroup[] = [
  {
    dimension: 'Length',
    units: [
      { symbol: 'cm', label: 'Centimeter (cm)', system: 'metric' },
      { symbol: 'm', label: 'Meter (m)', system: 'metric' },
      { symbol: 'km', label: 'Kilometer (km)', system: 'metric' },
      { symbol: 'ft', label: 'Foot (ft)', system: 'imperial' },
    ],
  },
];

export function defaultPreferences(): UnitPreferences {
  return {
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
    currency_rates: { USD: 1, EUR: 0.9 },
    metric_temperature: 'C',
    imperial_temperature: 'F',
  };
}

/** The display text the fake computes for A1 (1 m) in a mode and preferences. */
function lengthText(mode: string, prefs: UnitPreferences): string {
  if (mode === 'Imperial') return '3.28 ft';
  if (mode === 'Metric' && prefs.metric_length === 'cm') return '100 cm';
  if (mode === 'Metric' && prefs.metric_length === 'km') return '0.001 km';
  return '1 m';
}

/** A stand-in for the Rust commands the viewer uses. */
export class FakeBackend {
  sheets: Array<{ name: string; cells: Record<string, CellData> }> = [
    {
      name: 'Summary',
      cells: {
        A1: cell('1 m', { display_unit: 'ft' }),
        B2: cell('42 USD', { formula: '=A1*42', storage_unit: 'USD' }),
      },
    },
    { name: 'Costs', cells: { A1: cell('7 hr') } },
  ];
  activeSheet = 0;
  displayMode = 'AsEntered';
  preferences = defaultPreferences();
  currentFile: string | null = null;
  pending: string[] = [];
  loadError: unknown = null;
  loadWarnings: LoadWarning[] = [];
  exportError: unknown = null;

  handle = async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
    switch (command) {
      case 'import_ios_pending_documents': {
        const files = this.pending;
        this.pending = [];
        return files;
      }
      case 'list_example_workbooks':
        return [['aws_cost_estimator.usheet', 'AWS Cost Estimator']];
      case 'get_example_workbook_path':
        return `/app/Documents/Unicel/Examples/${String(args?.filename)}`;
      case 'load_workbook':
        if (this.loadError) throw this.loadError;
        this.currentFile = String(args?.path);
        this.activeSheet = 0;
        return null;
      case 'get_load_warnings':
        return this.loadWarnings;
      case 'get_current_file':
        return this.currentFile;
      case 'get_workbook_info':
        return {
          name: 'aws_cost_estimator',
          sheet_names: this.sheets.map((s) => s.name),
          active_sheet_index: this.activeSheet,
          is_dirty: false,
        };
      case 'get_display_mode':
        return this.displayMode;
      case 'set_display_mode':
        this.displayMode = String(args?.mode);
        return null;
      case 'set_active_sheet':
        this.activeSheet = Number(args?.index);
        return null;
      case 'get_sheet_cells': {
        const sheet = this.sheets[Number(args?.sheetIndex)];
        if (!sheet) throw { kind: 'sheet_not_found', message: 'Sheet not found' };
        // The backend computes the display text in the current mode and
        // preferences; a formula in USD follows the EUR rate.
        return Object.entries(sheet.cells).map(([address, data]) => {
          let text = data.display_text;
          if (text === '1 m') text = lengthText(this.displayMode, this.preferences);
          if (text === '42 USD' && this.preferences.currency === 'EUR') {
            text = `${42 * (this.preferences.currency_rates.EUR ?? 1)} EUR`;
          }
          return [address, { ...data, display_text: text }];
        });
      }
      case 'get_unit_preferences':
        return { ...this.preferences };
      case 'list_units':
        return UNIT_GROUPS;
      case 'get_base_units_in_use':
        return ['m', 'USD'];
      case 'update_unit_preferences':
        this.preferences = args?.preferences as UnitPreferences;
        return null;
      case 'export_to_excel_folder':
        if (this.exportError) throw this.exportError;
        return {
          path: '/var/mobile/Documents/Unicel/Exports/aws_cost_estimator.xlsx',
          file_name: 'aws_cost_estimator.xlsx',
        };
      case 'prepare_bug_report':
        return {
          recipient: 'bugs@example.com',
          subject: 'Unicel iOS Bug Report v0.6.0',
          body: `User Comment:\n${args?.comment}`,
        };
      default:
        throw `unexpected command ${command}`;
    }
  };
}

/** The arguments of the calls to `command`. */
export function argsOf(invoke: Mock, command: string): unknown[] {
  return invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

/** The arguments of the latest call to `command`. */
export function lastArgsOf(invoke: Mock, command: string): unknown {
  const calls = argsOf(invoke, command);
  return calls[calls.length - 1];
}
