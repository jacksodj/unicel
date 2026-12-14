// The wire types of the Tauri commands: what the Rust DTOs serialise to.
//
// Every type the frontend reads from a command is declared here, and only
// here. They are written by hand, so two tests keep them in step with Rust
// through one checked-in fixture, `src/api/dto-contract.json`:
// - `crates/unicel-app/tests/dto_contract.rs` serialises each Rust DTO and compares
//   its field names (and the strings of each enum) with the fixture;
// - `src/api/dtos.test.ts` compares typed samples of these types with it.
// A field added, removed or renamed on one side only fails one of the two.

/** `commands::workbook::WorkbookInfo` (`get_workbook_info`). */
export interface WorkbookInfo {
  name: string;
  sheet_names: string[];
  active_sheet_index: number;
  is_dirty: boolean;
}

/** `core::workbook::DisplayPreference`, by name (`get_display_mode`, `set_display_mode`). */
export type DisplayMode = 'AsEntered' | 'Metric' | 'Imperial';

/** `core::settings::MetricSystem`. */
export type MetricSystem = 'CGS' | 'MKS';

/** `core::settings::UnitPreferences` (`get_unit_preferences`, `update_unit_preferences`). */
export interface UnitPreferences {
  metric_system: MetricSystem;
  metric_length: string;
  metric_mass: string;
  metric_time: string;
  imperial_length: string;
  imperial_mass: string;
  imperial_time: string;
  digital_storage_unit: string;
  time_rate_unit: string;
  currency: string;
  currency_rates: Record<string, number>;
  metric_temperature: string;
  imperial_temperature: string;
}

/** `core::display::UnitSystem`. */
export type UnitSystem = 'metric' | 'imperial';

/** A unit the preferences can choose (`core::display::UnitOption`). */
export interface UnitOption {
  symbol: string;
  label: string;
  /** The system it belongs to; null for units both use (time, bytes). */
  system: UnitSystem | null;
}

/** The units of one dimension (`core::display::UnitGroup`, from `list_units`). */
export interface UnitGroup {
  dimension: string;
  units: UnitOption[];
}

/** `commands::workbook::NamedRangeInfo` (`list_named_ranges`). */
export interface NamedRangeInfo {
  name: string;
  sheet_index: number;
  cell_address: string;
}

/** What Undo and Redo would do (`commands::HistoryState`). */
export interface HistoryState {
  can_undo: boolean;
  can_redo: boolean;
  /** The step Undo would undo ("Edit B3"), if any. */
  undo_label: string | null;
  /** The step Redo would redo, if any. */
  redo_label: string | null;
}

/** Something in a loaded file that could not be read as written (`formats::json::LoadWarning`). */
export interface LoadWarning {
  /** The sheet concerned, as named in the file. */
  sheet: string | null;
  /** The cell concerned, as written in the file. */
  cell: string | null;
  message: string;
}

/**
 * A cell's value on the wire (`commands::workbook::CellValueData`): tagged
 * with `type` in PascalCase.
 */
export type CellValueData =
  | { type: 'Empty' }
  | { type: 'Number'; value: number }
  | { type: 'Text'; text: string }
  | { type: 'Error'; message: string }
  | { type: 'Boolean'; value: boolean };

/**
 * A cell on the wire (`commands::workbook::CellData`). `Option<String>`
 * arrives as `null`. `src/api/cells.ts` converts it to the frontend `Cell`.
 */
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

/** `commands::error::ErrorKind`: the stable kind of a failed command. */
export type ErrorKind =
  | 'no_workbook'
  | 'invalid_address'
  | 'invalid_input'
  | 'circular_reference'
  | 'name_exists'
  | 'name_not_found'
  | 'sheet_exists'
  | 'sheet_not_found'
  | 'io'
  | 'file_format'
  | 'export'
  | 'internal';

/**
 * What a failed command rejects with (`commands::error::CommandError`).
 * Code that catches one reads it through `src/api/errors.ts`, which also
 * copes with other thrown values.
 */
export interface CommandErrorData {
  kind: ErrorKind;
  message: string;
}

/** A bug report e-mail (`unicel_app::BugReportPayload`, from `prepare_bug_report`). */
export interface BugReportPayload {
  /** The address to send the report to (the shell's `BUG_REPORT_ADDRESS`). */
  recipient: string;
  subject: string;
  body: string;
}

/** An Excel file written to the platform's export folder (`unicel_app::ExportedFile`, from `export_to_excel_folder`). */
export interface ExportedFile {
  path: string;
  /** Its file name (`Budget.xlsx`). */
  file_name: string;
}
