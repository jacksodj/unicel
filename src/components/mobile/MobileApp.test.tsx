import { describe, expect, it, vi, beforeEach } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MobileApp } from './MobileApp';
import { commandNames } from '../../test/commands';
import {
  FakeBackend,
  argsOf as argsOfCall,
  lastArgsOf as lastArgsOfCall,
} from '../../test/mobileBackend';

const invoke = vi.hoisted(() => vi.fn());
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
const opener = vi.hoisted(() => ({ openUrl: vi.fn() }));
/** The handlers `listen` registered, by event name. */
const listeners = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => unknown>());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);
vi.mock('@tauri-apps/plugin-opener', () => opener);
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (event: string, handler: (event: { payload: unknown }) => unknown) => {
    listeners.set(event, handler);
    return () => listeners.delete(event);
  }),
}));

let backend: FakeBackend;

beforeEach(() => {
  backend = new FakeBackend();
  invoke.mockReset();
  invoke.mockImplementation(backend.handle);
  opener.openUrl.mockReset();
  listeners.clear();
});

const argsOf = (command: string) => argsOfCall(invoke, command);
const lastArgsOf = (command: string) => lastArgsOfCall(invoke, command);

async function openExample() {
  render(<MobileApp />);
  fireEvent.click(await screen.findByRole('button', { name: /Open Example/ }));
  fireEvent.click(await screen.findByRole('button', { name: /AWS Cost Estimator/ }));
  await screen.findByRole('grid', { name: 'Spreadsheet' });
}

describe('MobileApp', () => {
  it('imports workbooks waiting in the iOS inbox when it starts', async () => {
    render(<MobileApp />);
    await waitFor(() => expect(commandNames(invoke)).toContain('import_ios_pending_documents'));
    expect(screen.getByRole('button', { name: /Open Spreadsheet/ })).toBeInTheDocument();
  });

  it('opens an example and shows each cell by its display text', async () => {
    await openExample();
    expect(argsOf('get_example_workbook_path')).toEqual([
      { filename: 'aws_cost_estimator.usheet' },
    ]);
    expect(argsOf('load_workbook')).toEqual([
      { path: '/app/Documents/Unicel/Examples/aws_cost_estimator.usheet' },
    ]);
    expect(argsOf('get_sheet_cells')).toEqual([{ sheetIndex: 0 }]);
    expect(await screen.findByText('1 m')).toBeInTheDocument();
    expect(screen.getByText('42 USD')).toBeInTheDocument();
    expect(screen.getByText('aws_cost_estimator')).toBeInTheDocument();
    // The toolbar shows the display mode the file was saved with.
    expect(screen.getByRole('radio', { name: 'As Entered' })).toHaveAttribute(
      'aria-checked',
      'true'
    );
  });

  it('switches sheets and shows the other sheet’s cells', async () => {
    await openExample();
    await screen.findByText('1 m');
    fireEvent.click(screen.getByRole('button', { name: /Summary/ }));
    fireEvent.click(await screen.findByRole('button', { name: 'Costs' }));
    expect(await screen.findByText('7 hr')).toBeInTheDocument();
    expect(screen.queryByText('1 m')).not.toBeInTheDocument();
    expect(argsOf('set_active_sheet')).toEqual([{ index: 1 }]);
    expect(lastArgsOf('get_sheet_cells')).toEqual({ sheetIndex: 1 });
  });

  it('offers the three display modes and starts in the workbook’s', async () => {
    backend.displayMode = 'Metric';
    await openExample();
    const modes = within(screen.getByRole('radiogroup', { name: 'Display units' }));
    expect(modes.getAllByRole('radio').map((radio) => radio.textContent)).toEqual([
      'As Entered',
      'Metric',
      'Imperial',
    ]);
    expect(modes.getByRole('radio', { name: 'Metric' })).toHaveAttribute('aria-checked', 'true');
  });

  it.each([
    // The mode chosen, the mode the file starts in, the metric length unit, A1's text.
    ['As Entered', 'Imperial', 'm', '1 m'],
    ['Metric', 'AsEntered', 'cm', '100 cm'],
    ['Imperial', 'AsEntered', 'm', '3.28 ft'],
  ])('switches to %s and reloads the display text', async (label, start, length, text) => {
    backend.displayMode = start;
    backend.preferences.metric_length = length;
    await openExample();
    await screen.findByText('42 USD');
    expect(screen.queryByText(text)).not.toBeInTheDocument();
    const before = argsOf('get_sheet_cells').length;
    fireEvent.click(screen.getByRole('radio', { name: label }));
    const mode = label === 'As Entered' ? 'AsEntered' : label;
    await waitFor(() => expect(lastArgsOf('set_display_mode')).toEqual({ mode }));
    await waitFor(() =>
      expect(screen.getByRole('radio', { name: label })).toHaveAttribute('aria-checked', 'true')
    );
    expect(await screen.findByText(text)).toBeInTheDocument();
    await waitFor(() => expect(argsOf('get_sheet_cells').length).toBe(before + 1));
    expect(await screen.findByText(`Display mode changed to ${mode}`)).toBeInTheDocument();
  });

  it('shows the tapped cell in the status bar', async () => {
    await openExample();
    await screen.findByText('42 USD');
    // B2 lies one column and one row past the headers (48 x 44 at zoom 1).
    fireEvent.click(screen.getByRole('grid', { name: 'Spreadsheet' }), {
      clientX: 48 + 100 + 10,
      clientY: 44 + 44 + 10,
    });
    expect(await screen.findByText('=A1*42')).toBeInTheDocument();
    expect(screen.getByRole('gridcell', { name: 'B2' })).toHaveAttribute('aria-selected', 'true');
    expect(screen.getAllByText('42 USD')).toHaveLength(2);
  });

  it('opens a workbook shared with the app from the iOS inbox', async () => {
    backend.pending = ['/app/Documents/Unicel/Imports/shared.usheet'];
    render(<MobileApp />);
    expect(await screen.findByText('1 m')).toBeInTheDocument();
    expect(argsOf('load_workbook')).toEqual([
      { path: '/app/Documents/Unicel/Imports/shared.usheet' },
    ]);
  });

  it('opens a workbook the app was asked to open (ios-open-files)', async () => {
    render(<MobileApp />);
    await waitFor(() => expect(listeners.has('ios-open-files')).toBe(true));
    await act(async () => {
      await listeners.get('ios-open-files')?.({
        payload: ['/tmp/notes.txt', '/app/Documents/Unicel/Imports/opened.usheet'],
      });
    });
    expect(await screen.findByText('1 m')).toBeInTheDocument();
    expect(argsOf('load_workbook')).toEqual([
      { path: '/app/Documents/Unicel/Imports/opened.usheet' },
    ]);
  });

  it('shows the backend’s message when a workbook cannot be loaded', async () => {
    backend.loadError = { kind: 'file_format', message: 'Unsupported version 9.0' };
    render(<MobileApp />);
    fireEvent.click(await screen.findByRole('button', { name: /Open Example/ }));
    fireEvent.click(await screen.findByRole('button', { name: /AWS Cost Estimator/ }));
    expect(await screen.findByText('Unsupported version 9.0')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Try Another File' }));
    expect(screen.getByRole('button', { name: /Open Spreadsheet/ })).toBeInTheDocument();
  });

  it('sends a bug report as an e-mail with the prepared subject and body', async () => {
    render(<MobileApp />);
    fireEvent.click(await screen.findByRole('button', { name: /Report a Problem/ }));
    const dialogBox = screen.getByRole('heading', { name: 'Report a Problem' }).parentElement!
      .parentElement!;
    fireEvent.change(within(dialogBox).getByLabelText('Bug report details'), {
      target: { value: 'Grid is blank' },
    });
    fireEvent.click(within(dialogBox).getByRole('button', { name: 'Send Report' }));
    await waitFor(() => expect(opener.openUrl).toHaveBeenCalledTimes(1));
    expect(argsOf('prepare_bug_report')).toEqual([{ comment: 'Grid is blank' }]);
    const url = String(opener.openUrl.mock.calls[0]?.[0]);
    // The address comes from the shell (`BUG_REPORT_ADDRESS` in src-tauri).
    expect(url.startsWith('mailto:bugs@example.com?subject=')).toBe(true);
    expect(url).toContain(encodeURIComponent('Unicel iOS Bug Report v0.6.0'));
    expect(url).toContain(encodeURIComponent('User Comment:\nGrid is blank'));
    await waitFor(() =>
      expect(screen.queryByRole('heading', { name: 'Report a Problem' })).not.toBeInTheDocument()
    );
  });

  it('keeps the bug report dialog open with the error when preparing it fails', async () => {
    invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === 'prepare_bug_report') throw { kind: 'internal', message: 'No logs' };
      return backend.handle(command, args);
    });
    render(<MobileApp />);
    fireEvent.click(await screen.findByRole('button', { name: /Report a Problem/ }));
    fireEvent.change(screen.getByLabelText('Bug report details'), { target: { value: 'x' } });
    fireEvent.click(screen.getByRole('button', { name: 'Send Report' }));
    expect(await screen.findByText('No logs')).toBeInTheDocument();
    expect(opener.openUrl).not.toHaveBeenCalled();
  });
});
