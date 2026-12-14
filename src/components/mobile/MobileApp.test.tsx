import { describe, expect, it, vi, beforeEach } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { MobileApp, BUG_REPORT_ADDRESS } from './MobileApp';
import App from '../../App';
import type { CellData } from '../../api/dtos';
import { commandNames } from '../../test/commands';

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

function cell(displayText: string, extra: Partial<CellData> = {}): CellData {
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

/** A stand-in for the Rust commands the viewer uses. */
class FakeBackend {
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
  currentFile: string | null = null;
  pending: string[] = [];
  loadError: unknown = null;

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
        // The backend computes the display text in the current mode.
        return Object.entries(sheet.cells).map(([address, data]) => [
          address,
          this.displayMode === 'Imperial' && data.display_text === '1 m'
            ? { ...data, display_text: '3.28 ft' }
            : data,
        ]);
      }
      case 'prepare_bug_report':
        return { subject: 'Unicel iOS Bug Report v0.6.0', body: `User Comment:\n${args?.comment}` };
      default:
        throw `unexpected command ${command}`;
    }
  };
}

let backend: FakeBackend;

beforeEach(() => {
  backend = new FakeBackend();
  invoke.mockReset();
  invoke.mockImplementation(backend.handle);
  opener.openUrl.mockReset();
  listeners.clear();
});

/** The arguments of the calls to `command`. */
function argsOf(command: string) {
  return invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

/** The arguments of the latest call to `command`. */
function lastArgsOf(command: string) {
  const calls = argsOf(command);
  return calls[calls.length - 1];
}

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
    expect(screen.getByRole('button', { name: /currently As Entered/ })).toBeInTheDocument();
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

  it('switches to imperial units and reloads the display text', async () => {
    await openExample();
    await screen.findByText('1 m');
    // As Entered -> Metric -> Imperial; each switch reloads the cells.
    fireEvent.click(screen.getByRole('button', { name: /Toggle display units/ }));
    await screen.findByRole('button', { name: /currently Metric/ });
    expect(argsOf('set_display_mode')).toEqual([{ mode: 'Metric' }]);
    fireEvent.click(screen.getByRole('button', { name: /currently Metric/ }));
    expect(await screen.findByText('3.28 ft')).toBeInTheDocument();
    expect(lastArgsOf('set_display_mode')).toEqual({ mode: 'Imperial' });
    expect(argsOf('get_sheet_cells')).toHaveLength(3);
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
    expect(url.startsWith(`mailto:${BUG_REPORT_ADDRESS}?subject=`)).toBe(true);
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

describe('App on an iPhone', () => {
  it('shows the mobile viewer', async () => {
    const userAgent = vi
      .spyOn(navigator, 'userAgent', 'get')
      .mockReturnValue('Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)');
    try {
      render(<App />);
      expect(await screen.findByRole('button', { name: /Open Example/ })).toBeInTheDocument();
      expect(commandNames(invoke)).not.toContain('create_workbook');
    } finally {
      userAgent.mockRestore();
    }
  });
});
