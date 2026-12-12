import { describe, expect, it, vi, beforeEach } from 'vitest';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import UnitPreferencesDialog from './UnitPreferencesDialog';
import type { UnitGroup, UnitPreferences } from '../api/tauri';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

const metric = (symbol: string, label: string) => ({ symbol, label, system: 'metric' as const });
const imperial = (symbol: string, label: string) => ({
  symbol,
  label,
  system: 'imperial' as const,
});
const either = (symbol: string, label: string) => ({ symbol, label, system: null });

/** What `list_units` sends (abridged, with one unit the dialog never hard-coded). */
const UNIT_GROUPS: UnitGroup[] = [
  {
    dimension: 'Length',
    units: [
      metric('mm', 'Millimeter (mm)'),
      metric('cm', 'Centimeter (cm)'),
      metric('m', 'Meter (m)'),
      metric('km', 'Kilometer (km)'),
      imperial('in', 'Inch (in)'),
      imperial('ft', 'Foot (ft)'),
      imperial('yd', 'Yard (yd)'),
      imperial('mi', 'Mile (mi)'),
    ],
  },
  {
    dimension: 'Mass',
    units: [
      metric('mg', 'Milligram (mg)'),
      metric('g', 'Gram (g)'),
      metric('kg', 'Kilogram (kg)'),
      imperial('oz', 'Ounce (oz)'),
      imperial('lb', 'Pound (lb)'),
    ],
  },
  {
    dimension: 'Time',
    units: [
      either('s', 'Second (s)'),
      either('min', 'Minute (min)'),
      either('hr', 'Hour (hr)'),
      either('day', 'Day (day)'),
      either('month', 'Month (month)'),
      either('year', 'Year (year)'),
      either('quarter', 'Quarter (quarter)'),
    ],
  },
  {
    dimension: 'Temperature',
    units: [
      metric('C', 'Celsius (°C)'),
      metric('K', 'Kelvin (K)'),
      imperial('F', 'Fahrenheit (°F)'),
    ],
  },
  {
    dimension: 'DigitalStorage',
    units: ['B', 'KB', 'MB', 'GB', 'TB', 'PB'].map((s) => either(s, s)),
  },
];

function defaults(): UnitPreferences {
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
    currency_rates: { USD: 1 },
    metric_temperature: 'C',
    imperial_temperature: 'F',
  };
}

let stored: UnitPreferences;

beforeEach(() => {
  stored = defaults();
  invoke.mockReset();
  invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    switch (command) {
      case 'get_unit_preferences':
        return { ...stored };
      case 'list_units':
        return UNIT_GROUPS;
      case 'get_base_units_in_use':
        return [];
      case 'set_metric_system':
        // The backend owns what CGS and MKS mean.
        stored =
          args?.system === 'CGS'
            ? { ...stored, metric_system: 'CGS', metric_length: 'cm', metric_mass: 'g' }
            : { ...stored, metric_system: 'MKS', metric_length: 'm', metric_mass: 'kg' };
        return null;
      case 'update_unit_preferences':
        stored = args?.preferences as UnitPreferences;
        return null;
      default:
        throw `unexpected command ${command}`;
    }
  });
});

const optionValues = (select: HTMLElement) =>
  within(select)
    .getAllByRole('option')
    .map((option) => (option as HTMLOptionElement).value);

async function renderDialog(onClose = vi.fn(), onSave = vi.fn()) {
  render(<UnitPreferencesDialog isOpen onClose={onClose} onSave={onSave} sheetIndex={1} />);
  await screen.findByRole('dialog', { name: 'Unit Preferences' });
  return { onClose, onSave };
}

describe('UnitPreferencesDialog', () => {
  it('offers the units the backend lists, split by system', async () => {
    await renderDialog();
    expect(optionValues(screen.getByLabelText('Length Unit'))).toEqual(['mm', 'cm', 'm', 'km']);
    expect(optionValues(screen.getByLabelText('Mass Unit'))).toEqual(['mg', 'g', 'kg']);
    expect(optionValues(screen.getByLabelText('Time Unit'))).toEqual([
      's',
      'min',
      'hr',
      'day',
      'month',
      'year',
      'quarter',
    ]);
    expect(optionValues(screen.getByLabelText('Temperature Unit'))).toEqual(['C', 'K']);
    expect(screen.getByRole('option', { name: 'Meter (m)' })).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith('get_base_units_in_use', { sheetIndex: 1 });

    await userEvent.click(screen.getByRole('tab', { name: /Imperial System/ }));
    expect(optionValues(screen.getByLabelText('Length Unit'))).toEqual(['in', 'ft', 'yd', 'mi']);
    expect(optionValues(screen.getByLabelText('Temperature Unit'))).toEqual(['F']);

    await userEvent.click(screen.getByRole('tab', { name: /Digital Storage/ }));
    expect(optionValues(screen.getByLabelText('Default Digital Storage Unit'))).toEqual([
      'B',
      'KB',
      'MB',
      'GB',
      'TB',
      'PB',
    ]);

    await userEvent.click(screen.getByRole('tab', { name: /Time Rates/ }));
    expect(optionValues(screen.getByLabelText('Time Unit for Rates'))).toContain('quarter');
  });

  it('asks the backend for the CGS units instead of knowing them', async () => {
    const { onSave } = await renderDialog();
    await userEvent.click(screen.getByRole('radio', { name: /CGS/ }));

    await waitFor(() => expect(screen.getByLabelText('Length Unit')).toHaveValue('cm'));
    expect(screen.getByLabelText('Mass Unit')).toHaveValue('g');
    expect(invoke).toHaveBeenCalledWith('set_metric_system', { system: 'CGS' });

    await userEvent.click(screen.getByRole('button', { name: 'Save Changes' }));
    await waitFor(() => expect(onSave).toHaveBeenCalled());
    expect(stored.metric_system).toBe('CGS');
    expect(stored.metric_length).toBe('cm');
  });

  it('keeps other unsaved choices when the metric system changes', async () => {
    await renderDialog();
    await userEvent.selectOptions(screen.getByLabelText('Time Unit'), 'hr');
    await userEvent.click(screen.getByRole('radio', { name: /CGS/ }));
    await waitFor(() => expect(screen.getByLabelText('Length Unit')).toHaveValue('cm'));
    expect(screen.getByLabelText('Time Unit')).toHaveValue('hr');
  });

  it('puts the preferences back when cancelled after choosing a metric system', async () => {
    const { onClose } = await renderDialog();
    await userEvent.click(screen.getByRole('radio', { name: /CGS/ }));
    await waitFor(() => expect(screen.getByLabelText('Length Unit')).toHaveValue('cm'));

    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(stored).toEqual(defaults());
  });

  it('writes nothing when cancelled without choosing a metric system', async () => {
    const { onClose } = await renderDialog();
    await userEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(invoke).not.toHaveBeenCalledWith('update_unit_preferences', expect.anything());
  });

  it('still shows a preference the unit list does not have', async () => {
    stored = { ...stored, metric_length: 'furlong' };
    await renderDialog();
    const length = screen.getByLabelText('Length Unit');
    expect(length).toHaveValue('furlong');
    expect(optionValues(length)[0]).toBe('furlong');
  });
});
