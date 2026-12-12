import { describe, expect, it, vi, beforeEach } from 'vitest';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import Spreadsheet from './Spreadsheet';
import type { CellData, LoadWarning } from '../api/tauri';

const invoke = vi.hoisted(() => vi.fn());
const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

/** A small in-memory stand-in for the Rust command layer. */
class FakeBackend {
  name = 'Untitled';
  dirty = false;
  currentFile: string | null = null;
  cells = new Map<string, CellData>();
  names = new Map<string, string>(); // name -> cell address (sheet 0)
  loadWarnings: LoadWarning[] = [];
  displayMode = 'AsEntered';
  sheetNames = ['Sheet1'];
  activeSheet = 0;
  setCellError: unknown = null;
  /** Undo and redo steps: a label and the cells on the other side of the step. */
  undoSteps: Array<{ label: string; cells: Map<string, CellData> }> = [];
  redoSteps: Array<{ label: string; cells: Map<string, CellData> }> = [];
  calls: Array<[string, Record<string, unknown> | undefined]> = [];

  handle = async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
    this.calls.push([command, args]);
    switch (command) {
      case 'create_workbook':
        this.name = String(args?.name);
        this.dirty = false;
        this.cells.clear();
        this.undoSteps = [];
        this.redoSteps = [];
        return null;
      case 'get_workbook_info':
        return {
          name: this.name,
          sheet_names: this.sheetNames,
          active_sheet_index: this.activeSheet,
          is_dirty: this.dirty,
        };
      case 'set_active_sheet':
        this.activeSheet = Number(args?.index);
        return null;
      case 'get_sheet_cells':
        return [...this.cells.entries()];
      case 'set_cell': {
        if (this.setCellError) throw this.setCellError;
        const data: CellData = {
          value: { type: 'Text', text: String(args?.value) },
          storage_unit: '',
          display_unit: null,
          formula: null,
          warning: null,
          display_text: String(args?.value),
          edit_text: String(args?.value),
        };
        this.undoSteps.push({ label: `Edit ${String(args?.address)}`, cells: new Map(this.cells) });
        this.redoSteps = [];
        this.cells.set(String(args?.address), data);
        this.dirty = true;
        return data;
      }
      case 'load_workbook':
        this.currentFile = String(args?.path);
        this.name = 'Loaded';
        this.dirty = false;
        this.cells = new Map<string, CellData>([
          [
            'A1',
            {
              value: { type: 'Number', value: 5 },
              storage_unit: 'm',
              display_unit: null,
              formula: null,
              warning: null,
              display_text: '5 m',
              edit_text: '5 m',
            },
          ],
          [
            'A2',
            {
              value: { type: 'Number', value: 0.07 },
              storage_unit: '%',
              display_unit: null,
              formula: null,
              warning: null,
              display_text: '7.00%',
              edit_text: '7%',
            },
          ],
        ]);
        return null;
      case 'get_history_state': {
        const undo = this.undoSteps[this.undoSteps.length - 1];
        const redo = this.redoSteps[this.redoSteps.length - 1];
        return {
          can_undo: undo !== undefined,
          can_redo: redo !== undefined,
          undo_label: undo?.label ?? null,
          redo_label: redo?.label ?? null,
        };
      }
      case 'undo':
      case 'redo': {
        const [from, to] =
          command === 'undo' ? [this.undoSteps, this.redoSteps] : [this.redoSteps, this.undoSteps];
        const step = from.pop();
        if (!step) {
          throw { kind: 'invalid_input', message: `Nothing to ${command}` };
        }
        to.push({ label: step.label, cells: this.cells });
        this.cells = step.cells;
        this.dirty = true;
        return step.label;
      }
      case 'get_display_mode':
        return this.displayMode;
      case 'get_load_warnings':
        return this.loadWarnings;
      case 'save_workbook':
        this.currentFile = String(args?.path);
        this.dirty = false;
        return null;
      case 'get_current_file':
        return this.currentFile;
      case 'get_named_range_for_cell':
        for (const [name, address] of this.names) {
          if (address === args?.cellAddress) return name;
        }
        return null;
      case 'rename_named_range': {
        const address = this.names.get(String(args?.oldName));
        if (address === undefined) throw { kind: 'not_found', message: 'No such name' };
        this.names.delete(String(args?.oldName));
        this.names.set(String(args?.newName), address);
        this.dirty = true;
        return null;
      }
      case 'get_all_column_widths':
      case 'get_all_row_heights':
        return {};
      case 'get_base_units_in_use':
      case 'get_recent_files':
        return [];
      default:
        throw `FakeBackend: unexpected command ${command}`;
    }
  };

  commands(): string[] {
    return this.calls.map(([command]) => command);
  }
}

let backend: FakeBackend;

beforeEach(() => {
  backend = new FakeBackend();
  invoke.mockReset();
  invoke.mockImplementation(backend.handle);
  dialog.open.mockReset();
  dialog.save.mockReset();
});

const title = () => screen.getByRole('heading', { level: 1 });

async function renderApp() {
  render(<Spreadsheet />);
  await screen.findByText('Workbook initialized');
}

async function openFileWithShortcut(path: string) {
  dialog.open.mockResolvedValue(path);
  await act(async () => {
    fireEvent.keyDown(document, { key: 'o', ctrlKey: true });
  });
}

describe('opening a file', () => {
  it('lists every load warning in a dialog the user can dismiss', async () => {
    backend.loadWarnings = [
      { sheet: 'Sheet1', cell: 'B2', message: 'Formula could not be parsed; kept as text' },
      { sheet: 'Data', cell: null, message: 'Sheet renamed to Data (2)' },
      { sheet: null, cell: null, message: 'File was written by a newer version (1.3)' },
    ];
    await renderApp();

    await openFileWithShortcut('/work/budget.usheet');

    const warningsDialog = await screen.findByRole('dialog', {
      name: 'Some of this file could not be loaded',
    });
    expect(warningsDialog).toHaveAttribute('aria-modal', 'true');
    const items = within(warningsDialog).getAllByRole('listitem');
    expect(items.map((item) => item.textContent)).toEqual([
      'Sheet1!B2Formula could not be parsed; kept as text',
      'DataSheet renamed to Data (2)',
      'File was written by a newer version (1.3)',
    ]);
    expect(await screen.findByText('Workbook loaded with 3 warnings')).toBeInTheDocument();
    expect(backend.commands()).toContain('get_load_warnings');

    await userEvent.click(within(warningsDialog).getByRole('button', { name: 'OK' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('shows no warnings dialog after a clean load', async () => {
    await renderApp();
    await openFileWithShortcut('/work/clean.usheet');

    expect(await screen.findByText('Workbook loaded successfully')).toBeInTheDocument();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(title()).toHaveTextContent(/^Unicel - Loaded$/);
    expect(backend.calls).toContainEqual(['load_workbook', { path: '/work/clean.usheet' }]);
  });

  it('reports a typed backend error by its message', async () => {
    await renderApp();
    invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === 'load_workbook') throw { kind: 'io', message: 'File not found' };
      return backend.handle(command, args);
    });
    await openFileWithShortcut('/missing.usheet');

    expect(await screen.findByText('Failed to open workbook: File not found')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('Failed to open workbook: File not found');
  });
});

describe('unsaved-changes indicator', () => {
  it('follows the backend dirty flag through an edit and a save', async () => {
    await renderApp();
    expect(title()).toHaveTextContent(/^Unicel - Untitled$/);

    // Edit a cell: click starts editing, Enter commits
    await userEvent.click(document.querySelector('[data-cell="C3"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell C3' });
    await userEvent.type(editor, 'hello{Enter}');

    await waitFor(() => expect(title()).toHaveTextContent(/^Unicel - Untitled \*$/));
    expect(backend.calls).toContainEqual([
      'set_cell',
      { address: 'C3', value: 'hello', sheetIndex: 0, keepUnit: true },
    ]);

    // Save to the current file: the backend clears its flag and the title follows
    backend.currentFile = '/work/book.usheet';
    await act(async () => {
      fireEvent.keyDown(document, { key: 's', ctrlKey: true });
    });
    await waitFor(() => expect(title()).toHaveTextContent(/^Unicel - Untitled$/));
    expect(await screen.findByText('Workbook saved successfully')).toBeInTheDocument();
  });

  it('shows the message of a typed error when a cell edit is rejected', async () => {
    backend.setCellError = { kind: 'invalid_input', message: 'Unknown unit: furlongz' };
    await renderApp();

    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.type(editor, '3 furlongz{Enter}');

    expect(
      await screen.findByText('Failed to set cell: Unknown unit: furlongz')
    ).toBeInTheDocument();
    expect(title()).toHaveTextContent(/^Unicel - Untitled$/);
  });
});

describe('display mode', () => {
  it('follows the mode saved with the workbook that was opened', async () => {
    await renderApp();
    expect(screen.getByRole('button', { name: /as entered/i, pressed: true })).toBeInTheDocument();

    backend.displayMode = 'Metric';
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    await waitFor(() =>
      expect(screen.getByRole('button', { name: /metric/i, pressed: true })).toBeInTheDocument()
    );
  });
});

describe('leaving a cell without committing', () => {
  it('writes nothing when the edit is cancelled with Escape', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    // A1 holds 5 m. Clicking it starts an edit.
    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.type(editor, '{Escape}');

    await waitFor(() =>
      expect(screen.queryByRole('textbox', { name: 'Edit cell A1' })).not.toBeInTheDocument()
    );
    expect(backend.commands()).not.toContain('set_cell');
    expect(backend.cells.get('A1')?.value).toEqual({ type: 'Number', value: 5 });
  });

  it('writes nothing when an arrow key leaves an untouched edit', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    expect(editor).toHaveValue('5 m');
    await userEvent.type(editor, '{ArrowDown}');

    await waitFor(() =>
      expect(screen.queryByRole('textbox', { name: 'Edit cell A1' })).not.toBeInTheDocument()
    );
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 100));
    });
    expect(backend.commands()).not.toContain('set_cell');
  });

  it('moves to the next cell and writes nothing when Tab leaves an untouched edit', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.type(editor, '{Tab}');

    expect(await screen.findByRole('textbox', { name: 'Edit cell B1' })).toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: 'Edit cell A1' })).not.toBeInTheDocument();
    expect(backend.commands()).not.toContain('set_cell');
  });

  it('commits a changed edit and moves on when Tab leaves it', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.clear(editor);
    await userEvent.type(editor, '42{Tab}');

    await waitFor(() =>
      expect(backend.calls).toContainEqual([
        'set_cell',
        { address: 'A1', value: '42', sheetIndex: 0, keepUnit: true },
      ])
    );
    expect(await screen.findByRole('textbox', { name: 'Edit cell B1' })).toBeInTheDocument();
  });

  it('commits a changed edit when an arrow key leaves it', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.clear(editor);
    await userEvent.type(editor, '42{ArrowDown}');

    await waitFor(() =>
      expect(backend.calls).toContainEqual([
        'set_cell',
        { address: 'A1', value: '42', sheetIndex: 0, keepUnit: true },
      ])
    );
  });

  it('still clears the cell when its text is deleted and Enter is pressed', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.clear(editor);
    await userEvent.type(editor, '{Enter}');

    await waitFor(() =>
      expect(backend.calls).toContainEqual([
        'set_cell',
        { address: 'A1', value: '', sheetIndex: 0, keepUnit: true },
      ])
    );
  });
});

describe('renaming a named range from the formula bar', () => {
  it('uses rename_named_range instead of delete-then-create', async () => {
    backend.names.set('old_name', 'B2');
    await renderApp();

    await userEvent.click(document.querySelector('[data-cell="B2"]')!);
    const nameLabel = await screen.findByText('old_name');
    await userEvent.click(nameLabel);

    const nameInput = screen.getByDisplayValue('old_name');
    await userEvent.clear(nameInput);
    await userEvent.type(nameInput, 'new_name{Enter}');

    expect(await screen.findByText('Named range saved')).toBeInTheDocument();
    expect(backend.calls).toContainEqual([
      'rename_named_range',
      { oldName: 'old_name', newName: 'new_name' },
    ]);
    expect(backend.commands()).not.toContain('delete_named_range');
    expect(backend.commands()).not.toContain('create_named_range');
    expect(backend.names.get('new_name')).toBe('B2');
    await waitFor(() => expect(title()).toHaveTextContent(/\*$/));
  });
});

describe('text from the backend', () => {
  it('shows the display text and pre-fills the editor with the edit text', async () => {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');

    expect(document.querySelector('[data-cell="A2"]')).toHaveTextContent('7.00%');
    await userEvent.click(document.querySelector('[data-cell="A2"]')!);
    expect(await screen.findByRole('textbox', { name: 'Edit cell A2' })).toHaveValue('7%');
    expect(screen.getByPlaceholderText('Select a cell to edit...')).toHaveValue('7%');
  });
});

describe('the formula bar', () => {
  async function selectA1WithoutEditing() {
    await renderApp();
    await openFileWithShortcut('/work/book.usheet');
    await screen.findByText('Workbook loaded successfully');
    await userEvent.click(document.querySelector('[data-cell="A1"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell A1' });
    await userEvent.type(editor, '{Escape}');
    await waitFor(() =>
      expect(screen.queryByRole('textbox', { name: 'Edit cell A1' })).not.toBeInTheDocument()
    );
    return screen.getByPlaceholderText('Select a cell to edit...');
  }

  it('keeps what is typed in it instead of starting a cell edit', async () => {
    const formulaBar = await selectA1WithoutEditing();
    await userEvent.clear(formulaBar);
    await userEvent.type(formulaBar, '42');

    expect(formulaBar).toHaveValue('42');
    expect(screen.queryByRole('textbox', { name: /^Edit cell/ })).not.toBeInTheDocument();
    // Backspace edits the formula bar; it does not clear the selected cell.
    await userEvent.type(formulaBar, '{Backspace}');
    expect(formulaBar).toHaveValue('4');
    expect(backend.commands()).not.toContain('set_cell');
  });

  it('commits as typed for a cell that was selected without editing it', async () => {
    const formulaBar = await selectA1WithoutEditing();
    await userEvent.clear(formulaBar);
    await userEvent.type(formulaBar, '42{Enter}');

    await waitFor(() =>
      expect(backend.calls).toContainEqual([
        'set_cell',
        { address: 'A1', value: '42', sheetIndex: 0, keepUnit: false },
      ])
    );
  });
});

describe('sheets', () => {
  it('passes the sheet it shows to the commands that act on cells', async () => {
    backend.sheetNames = ['Sheet1', 'Sheet2'];
    await renderApp();
    expect(backend.calls).toContainEqual(['get_sheet_cells', { sheetIndex: 0 }]);

    await userEvent.click(screen.getByRole('button', { name: /^Sheet2/ }));
    await waitFor(() =>
      expect(backend.calls).toContainEqual(['get_sheet_cells', { sheetIndex: 1 }])
    );
    expect(backend.calls).toContainEqual(['set_active_sheet', { index: 1 }]);

    await userEvent.click(document.querySelector('[data-cell="B2"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell B2' });
    await userEvent.type(editor, 'x{Enter}');
    await waitFor(() =>
      expect(backend.calls).toContainEqual([
        'set_cell',
        { address: 'B2', value: 'x', sheetIndex: 1, keepUnit: true },
      ])
    );
  });
});

describe('undo and redo', () => {
  const undoButton = () => screen.getByRole('button', { name: /undo/i });
  const redoButton = () => screen.getByRole('button', { name: /redo/i });

  /**
   * Edit a cell through the grid's editor, leaving it with an arrow key (which
   * commits and selects the next cell without editing it), and wait for the
   * edit to land.
   */
  async function editCell(address: string, text: string) {
    await userEvent.click(document.querySelector(`[data-cell="${address}"]`)!);
    const editor = await screen.findByRole('textbox', { name: `Edit cell ${address}` });
    await userEvent.type(editor, `${text}{ArrowDown}`);
    await waitFor(() =>
      expect(screen.queryByRole('textbox', { name: /^Edit cell/ })).not.toBeInTheDocument()
    );
    await waitFor(() => expect(backend.commands()).toContain('set_cell'));
  }

  it('are disabled with an explanation when there is nothing to undo or redo', async () => {
    await renderApp();
    for (const [button, title] of [
      [undoButton(), 'Nothing to undo'],
      [redoButton(), 'Nothing to redo'],
    ] as const) {
      expect(button).toBeDisabled();
      expect(button).toHaveAttribute('aria-disabled', 'true');
      expect(button).toHaveAttribute('title', title);
    }
    expect(backend.commands()).toContain('get_history_state');
  });

  it('follow the history state and name the step', async () => {
    await renderApp();
    await editCell('C3', 'hello');

    await waitFor(() => expect(undoButton()).toBeEnabled());
    expect(undoButton()).toHaveAttribute('title', 'Undo Edit C3');
    expect(undoButton()).toHaveAttribute('aria-disabled', 'false');
    expect(redoButton()).toBeDisabled();
  });

  it('undo with the button, reload the grid and say what was undone', async () => {
    await renderApp();
    await editCell('C3', 'hello');
    await waitFor(() =>
      expect(document.querySelector('[data-cell="C3"]')).toHaveTextContent('hello')
    );
    await waitFor(() => expect(undoButton()).toBeEnabled());
    const callsBefore = backend.calls.length;

    await userEvent.click(undoButton());

    expect(await screen.findByText('Undid Edit C3')).toBeInTheDocument();
    const after = backend.commands().slice(callsBefore);
    expect(after[0]).toBe('undo');
    expect(after).toContain('get_sheet_cells');
    expect(after).toContain('get_workbook_info');
    await waitFor(() =>
      expect(document.querySelector('[data-cell="C3"]')).not.toHaveTextContent('hello')
    );
    await waitFor(() => expect(redoButton()).toBeEnabled());
    expect(redoButton()).toHaveAttribute('title', 'Redo Edit C3');
    expect(undoButton()).toBeDisabled();

    await userEvent.click(redoButton());
    expect(await screen.findByText('Redid Edit C3')).toBeInTheDocument();
    await waitFor(() =>
      expect(document.querySelector('[data-cell="C3"]')).toHaveTextContent('hello')
    );
  });

  it('Ctrl+Z undoes and Ctrl+Y or Ctrl+Shift+Z redoes while the grid has focus', async () => {
    await renderApp();
    await editCell('C3', 'hello');
    await waitFor(() => expect(undoButton()).toBeEnabled());
    const cell = document.querySelector('[data-cell="C3"]')!;

    await act(async () => {
      fireEvent.keyDown(cell, { key: 'z', ctrlKey: true });
    });
    expect(await screen.findByText('Undid Edit C3')).toBeInTheDocument();
    expect(backend.commands()).toContain('undo');

    await waitFor(() => expect(redoButton()).toBeEnabled());
    await act(async () => {
      fireEvent.keyDown(cell, { key: 'y', ctrlKey: true });
    });
    expect(await screen.findByText('Redid Edit C3')).toBeInTheDocument();

    await waitFor(() => expect(undoButton()).toBeEnabled());
    await act(async () => {
      fireEvent.keyDown(document.body, { key: 'z', metaKey: true });
    });
    await waitFor(() => expect(redoButton()).toBeEnabled());
    await act(async () => {
      fireEvent.keyDown(cell, { key: 'Z', ctrlKey: true, shiftKey: true });
    });
    await waitFor(() => expect(backend.commands().filter((c) => c === 'redo')).toHaveLength(2));
  });

  it('leaves Ctrl+Z to the cell editor and the formula bar', async () => {
    await renderApp();
    await editCell('C3', 'hello');
    await waitFor(() => expect(undoButton()).toBeEnabled());

    // In the cell editor
    await userEvent.click(document.querySelector('[data-cell="C4"]')!);
    const editor = await screen.findByRole('textbox', { name: 'Edit cell C4' });
    await act(async () => {
      fireEvent.keyDown(editor, { key: 'z', ctrlKey: true });
    });
    expect(backend.commands()).not.toContain('undo');
    await userEvent.type(editor, '{Escape}');
    await waitFor(() =>
      expect(screen.queryByRole('textbox', { name: 'Edit cell C4' })).not.toBeInTheDocument()
    );

    // In the formula bar
    const formulaBar = screen.getByPlaceholderText('Select a cell to edit...');
    await userEvent.click(formulaBar);
    await act(async () => {
      fireEvent.keyDown(formulaBar, { key: 'z', ctrlKey: true });
      fireEvent.keyDown(formulaBar, { key: 'y', ctrlKey: true });
    });
    expect(backend.commands()).not.toContain('undo');
    expect(backend.commands()).not.toContain('redo');
  });

  it('does nothing on Ctrl+Z when there is nothing to undo', async () => {
    await renderApp();
    await act(async () => {
      fireEvent.keyDown(document.body, { key: 'z', ctrlKey: true });
    });
    expect(backend.commands()).not.toContain('undo');
  });
});
