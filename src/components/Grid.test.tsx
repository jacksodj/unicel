import { describe, expect, it, vi, beforeEach } from 'vitest';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { useState } from 'react';
import Grid from './Grid';
import type { Cell, CellAddress } from '../types/workbook';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

beforeEach(() => {
  invoke.mockReset();
  invoke.mockImplementation(async (command: string) => {
    switch (command) {
      case 'get_all_column_widths':
      case 'get_all_row_heights':
        return {};
      case 'get_named_range_for_cell':
        return null;
      default:
        throw `unexpected command ${command}`;
    }
  });
});

function sampleCells(): Map<string, Cell> {
  return new Map<string, Cell>([
    ['A1', { value: { type: 'number', value: 100 }, storageUnit: 'm' }],
    ['B1', { value: { type: 'text', text: 'Label' }, storageUnit: '' }],
    [
      'A2',
      {
        value: { type: 'number', value: 15 },
        storageUnit: 'm',
        formula: '=A1+5s',
        warning: 'Incompatible units: m + s',
      },
    ],
    ['B2', { value: { type: 'error', message: 'Division by zero' }, storageUnit: '' }],
  ]);
}

/** A grid whose selection is owned by the test, as Spreadsheet owns it in the app. */
function Harness({ initial = null }: { initial?: CellAddress | null }) {
  const [selected, setSelected] = useState<CellAddress | null>(initial);
  return (
    <Grid
      cells={sampleCells()}
      rowCount={5}
      colCount={3}
      selectedCell={selected}
      onCellSelect={setSelected}
      onCellDoubleClick={() => {}}
      onEditValueChange={() => {}}
    />
  );
}

const cell = (address: string) => {
  const element = document.querySelector<HTMLElement>(`[data-cell="${address}"]`);
  if (!element) throw new Error(`no cell ${address}`);
  return element;
};

describe('Grid accessibility structure', () => {
  it('exposes a grid with counts including the header row and column', async () => {
    render(<Harness />);
    const grid = screen.getByRole('grid', { name: 'Spreadsheet' });
    expect(grid).toHaveAttribute('aria-rowcount', '6');
    expect(grid).toHaveAttribute('aria-colcount', '4');

    // 1 header row + 5 data rows
    expect(within(grid).getAllByRole('row')).toHaveLength(6);
    // Corner + A, B, C
    const headers = within(grid).getAllByRole('columnheader');
    expect(headers.map((h) => h.textContent)).toEqual(['', 'A', 'B', 'C']);
    expect(
      within(grid)
        .getAllByRole('rowheader')
        .map((h) => h.textContent)
    ).toEqual(['1', '2', '3', '4', '5']);
    expect(within(grid).getAllByRole('gridcell')).toHaveLength(15);
    await act(async () => {});
  });

  it('gives each cell its row and column index (offset by the headers)', async () => {
    render(<Harness />);
    expect(cell('A1')).toHaveAttribute('aria-rowindex', '2');
    expect(cell('A1')).toHaveAttribute('aria-colindex', '2');
    expect(cell('C5')).toHaveAttribute('aria-rowindex', '6');
    expect(cell('C5')).toHaveAttribute('aria-colindex', '4');
    await act(async () => {});
  });

  it('shows the formatted values and hides decorative icons from the accessible name', async () => {
    render(<Harness />);
    expect(cell('A1')).toHaveTextContent('100 m');
    expect(cell('B2')).toHaveTextContent('#ERROR: Division by zero');
    expect(screen.getByRole('gridcell', { name: '15 m' })).toBe(cell('A2'));
    await act(async () => {});
  });

  it('marks error and warning cells invalid and describes them', async () => {
    render(<Harness />);
    expect(cell('A2')).toHaveAttribute('aria-invalid', 'true');
    expect(cell('A2')).toHaveAccessibleDescription('Warning: Incompatible units: m + s');
    expect(cell('B2')).toHaveAttribute('aria-invalid', 'true');
    expect(cell('B2')).toHaveAccessibleDescription('Error: Division by zero');
    expect(cell('A1')).not.toHaveAttribute('aria-invalid');
    expect(cell('A1')).not.toHaveAttribute('aria-describedby');
    await act(async () => {});
  });

  it('puts exactly one cell in the Tab order: A1 when nothing is selected', async () => {
    render(<Harness />);
    const tabbable = screen.getAllByRole('gridcell').filter((c) => c.tabIndex === 0);
    expect(tabbable).toEqual([cell('A1')]);
    expect(
      screen.getAllByRole('gridcell').filter((c) => c.getAttribute('aria-selected') === 'true')
    ).toEqual([]);
    await act(async () => {});
  });

  it('selects the cell that Tab lands on when nothing was selected', async () => {
    render(<Harness />);
    act(() => cell('A1').focus());
    expect(cell('A1')).toHaveAttribute('aria-selected', 'true');
    await act(async () => {});
  });
});

describe('Grid keyboard navigation', () => {
  it('moves aria-selected and the tab stop with the arrow keys', async () => {
    render(<Harness initial={{ col: 'A', row: 1 }} />);
    expect(cell('A1')).toHaveAttribute('aria-selected', 'true');
    expect(cell('A1').tabIndex).toBe(0);

    fireEvent.keyDown(document, { key: 'ArrowRight' });
    expect(cell('B1')).toHaveAttribute('aria-selected', 'true');
    expect(cell('A1')).toHaveAttribute('aria-selected', 'false');
    expect(cell('B1').tabIndex).toBe(0);
    expect(cell('A1').tabIndex).toBe(-1);

    fireEvent.keyDown(document, { key: 'ArrowDown' });
    expect(cell('B2')).toHaveAttribute('aria-selected', 'true');

    fireEvent.keyDown(document, { key: 'ArrowLeft' });
    fireEvent.keyDown(document, { key: 'ArrowUp' });
    expect(cell('A1')).toHaveAttribute('aria-selected', 'true');
    await act(async () => {});
  });

  it('stops at the edges of the grid', async () => {
    render(<Harness initial={{ col: 'A', row: 1 }} />);
    fireEvent.keyDown(document, { key: 'ArrowUp' });
    fireEvent.keyDown(document, { key: 'ArrowLeft' });
    expect(cell('A1')).toHaveAttribute('aria-selected', 'true');

    for (let i = 0; i < 10; i++) {
      fireEvent.keyDown(document, { key: 'ArrowRight' });
      fireEvent.keyDown(document, { key: 'ArrowDown' });
    }
    expect(cell('C5')).toHaveAttribute('aria-selected', 'true');
    await act(async () => {});
  });

  it('keeps keyboard focus on the selected cell while focus is in the grid', async () => {
    render(<Harness initial={{ col: 'A', row: 1 }} />);
    act(() => cell('A1').focus());
    fireEvent.keyDown(cell('A1'), { key: 'ArrowDown' });
    expect(document.activeElement).toBe(cell('A2'));
    await act(async () => {});
  });

  it('starts editing when a printable key is typed on the selected cell', async () => {
    const onCellDoubleClick = vi.fn();
    const onEditValueChange = vi.fn();
    vi.useFakeTimers();
    try {
      render(
        <Grid
          cells={sampleCells()}
          rowCount={5}
          colCount={3}
          selectedCell={{ col: 'B', row: 3 }}
          onCellSelect={() => {}}
          onCellDoubleClick={onCellDoubleClick}
          onEditValueChange={onEditValueChange}
        />
      );
      fireEvent.keyDown(document, { key: '7' });
      expect(onCellDoubleClick).toHaveBeenCalledWith({ col: 'B', row: 3 });
      act(() => {
        vi.runAllTimers();
      });
      expect(onEditValueChange).toHaveBeenCalledWith('7');
    } finally {
      vi.useRealTimers();
    }
  });
});
