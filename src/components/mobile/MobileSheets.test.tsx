import { describe, expect, it, vi, beforeEach } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MobileApp } from './MobileApp';
import { NOT_SAVED_NOTE } from './MobileUnitPreferencesSheet';
import { commandNames } from '../../test/commands';
import { FakeBackend, argsOf as argsOfCall } from '../../test/mobileBackend';
import type { UnitPreferences } from '../../api/dtos';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));

let backend: FakeBackend;

beforeEach(() => {
  backend = new FakeBackend();
  invoke.mockReset();
  invoke.mockImplementation(backend.handle);
});

const argsOf = (command: string) => argsOfCall(invoke, command);

async function openExample() {
  render(<MobileApp />);
  fireEvent.click(await screen.findByRole('button', { name: /Open Example/ }));
  fireEvent.click(await screen.findByRole('button', { name: /AWS Cost Estimator/ }));
  await screen.findByRole('grid', { name: 'Spreadsheet' });
  await screen.findByText('42 USD');
}

function chooseAction(name: string) {
  fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
  fireEvent.click(screen.getByRole('menuitem', { name }));
}

describe('Unit preferences on mobile', () => {
  it('loads, changes a unit and a currency rate, applies them for the session', async () => {
    backend.displayMode = 'Metric';
    await openExample();
    chooseAction('Unit Preferences');

    const sheet = await screen.findByRole('dialog', { name: 'Unit Preferences' });
    expect(within(sheet).getByText(NOT_SAVED_NOTE)).toBeInTheDocument();
    const length = await within(sheet).findByLabelText('Length Unit');
    expect(argsOf('list_units')).toHaveLength(1);
    expect(
      within(length)
        .getAllByRole('option')
        .map((o) => o.textContent)
    ).toEqual(['Centimeter (cm)', 'Meter (m)', 'Kilometer (km)']);
    fireEvent.change(length, { target: { value: 'km' } });

    fireEvent.click(within(sheet).getByRole('tab', { name: 'Currency' }));
    const [preferred] = within(sheet).getAllByRole('combobox');
    fireEvent.change(preferred!, { target: { value: 'EUR' } });
    const rates = within(sheet).getAllByRole('spinbutton');
    // EUR, then USD (the base, fixed), in alphabetical order.
    expect(rates[1]).toBeDisabled();
    fireEvent.change(rates[0]!, { target: { value: '0.5' } });

    fireEvent.click(within(sheet).getByRole('button', { name: 'Apply' }));

    await waitFor(() => expect(argsOf('update_unit_preferences')).toHaveLength(1));
    const sent = (argsOf('update_unit_preferences')[0] as { preferences: UnitPreferences })
      .preferences;
    expect(sent.metric_length).toBe('km');
    expect(sent.currency).toBe('EUR');
    expect(sent.currency_rates).toEqual({ USD: 1, EUR: 0.5 });
    // The view shows the new units and the recalculated value.
    expect(await screen.findByText('0.001 km')).toBeInTheDocument();
    expect(screen.getByText('21 EUR')).toBeInTheDocument();
    expect(screen.getByText('Unit preferences applied for this session')).toBeInTheDocument();
    expect(screen.queryByRole('dialog', { name: 'Unit Preferences' })).not.toBeInTheDocument();
    // Nothing is written to the file.
    expect(commandNames(invoke)).not.toContain('save_workbook');
  });

  it('cancels without applying', async () => {
    await openExample();
    chooseAction('Unit Preferences');
    const sheet = await screen.findByRole('dialog', { name: 'Unit Preferences' });
    fireEvent.change(await within(sheet).findByLabelText('Length Unit'), {
      target: { value: 'km' },
    });
    fireEvent.click(within(sheet).getByRole('button', { name: 'Cancel' }));
    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: 'Unit Preferences' })).not.toBeInTheDocument()
    );
    expect(argsOf('update_unit_preferences')).toEqual([]);
  });
});

describe('Load warnings on mobile', () => {
  it('lists them after opening a file, can be dismissed and shown again', async () => {
    backend.loadWarnings = [
      { sheet: 'Summary', cell: 'C3', message: 'Unknown unit "zorks"; kept as text' },
      { sheet: null, cell: null, message: 'Saved by a newer version (2.0)' },
    ];
    await openExample();

    const sheet = await screen.findByRole('dialog', {
      name: 'Some of this file could not be loaded',
    });
    expect(
      within(sheet).getByText('2 items were skipped or changed while loading.')
    ).toBeInTheDocument();
    expect(within(sheet).getByText('Summary!C3')).toBeInTheDocument();
    expect(within(sheet).getByText('Unknown unit "zorks"; kept as text')).toBeInTheDocument();
    expect(within(sheet).getByText('Saved by a newer version (2.0)')).toBeInTheDocument();

    fireEvent.click(within(sheet).getByRole('button', { name: 'OK' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

    chooseAction('Load Warnings (2)');
    expect(await screen.findByRole('dialog')).toBeInTheDocument();
  });

  it('shows nothing when the file loaded clean', async () => {
    await openExample();
    expect(argsOf('get_load_warnings')).toHaveLength(1);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    expect(screen.queryByRole('menuitem', { name: /Load Warnings/ })).not.toBeInTheDocument();
  });
});

describe('Export to Excel on mobile', () => {
  it('exports into the app’s folder and says where the file is', async () => {
    await openExample();
    chooseAction('Export to Excel');

    const sheet = await screen.findByRole('dialog', { name: 'Exported to Excel' });
    expect(argsOf('export_to_excel_folder')).toEqual([undefined]);
    expect(sheet).toHaveTextContent(
      'aws_cost_estimator.xlsx is in the Files app: On My iPhone › Unicel › Exports.'
    );
    expect(
      within(sheet).getByText('/var/mobile/Documents/Unicel/Exports/aws_cost_estimator.xlsx')
    ).toBeInTheDocument();
    fireEvent.click(within(sheet).getByRole('button', { name: 'OK' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('reports a typed backend error', async () => {
    backend.exportError = { kind: 'io', message: 'Failed to create the export folder: disk full' };
    await openExample();
    chooseAction('Export to Excel');

    const sheet = await screen.findByRole('dialog', { name: 'Export failed' });
    expect(within(sheet).getByRole('alert')).toHaveTextContent(
      'Failed to create the export folder: disk full'
    );
  });
});
