import { describe, expect, it, vi } from 'vitest';
import { createRef } from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import GridCell, { type GridCellProps } from './GridCell';

function renderCell(overrides: Partial<GridCellProps> = {}) {
  const props: GridCellProps = {
    col: 'B',
    row: 3,
    colIndex: 1,
    cell: {
      value: { type: 'number', value: 5 },
      storageUnit: 'm',
      formula: '=A1*5',
      displayText: '5 m',
      editText: '=A1*5',
    },
    width: 120,
    height: 30,
    isSelected: false,
    isEditing: false,
    isAnyCellEditing: false,
    isPicker: false,
    isTabStop: false,
    descriptionId: undefined,
    editValue: '',
    editorRef: createRef<HTMLInputElement>(),
    onFocus: vi.fn(),
    onClick: vi.fn(),
    onDoubleClick: vi.fn(),
    onEditorChange: vi.fn(),
    onEditorKeyDown: vi.fn(),
    ...overrides,
  };
  render(
    <table>
      <tbody>
        <tr>
          <GridCell {...props} />
        </tr>
      </tbody>
    </table>
  );
  return props;
}

describe('GridCell', () => {
  it('shows the display text with the formula marker, sized and indexed', () => {
    const props = renderCell({ isTabStop: true, isSelected: true });
    const cell = screen.getByRole('gridcell');
    expect(cell).toHaveTextContent('ƒ5 m');
    expect(cell).toHaveAttribute('data-cell', 'B3');
    expect(cell).toHaveAttribute('aria-rowindex', '4');
    expect(cell).toHaveAttribute('aria-colindex', '3');
    expect(cell).toHaveAttribute('aria-selected', 'true');
    expect(cell).toHaveAttribute('title', '=A1*5');
    expect(cell.tabIndex).toBe(0);
    expect(cell.style.width).toBe('120px');
    fireEvent.click(cell);
    fireEvent.doubleClick(cell);
    expect(props.onClick).toHaveBeenCalled();
    expect(props.onDoubleClick).toHaveBeenCalled();
  });

  it('shows the editor while editing and ignores clicks on itself', () => {
    const props = renderCell({ isEditing: true, isAnyCellEditing: true, editValue: '=A1*6' });
    const editor = screen.getByRole('textbox', { name: 'Edit cell B3' });
    expect(editor).toHaveValue('=A1*6');
    expect(props.editorRef.current).toBe(editor);
    fireEvent.change(editor, { target: { value: '=A1*7' } });
    fireEvent.keyDown(editor, { key: 'Enter' });
    fireEvent.click(editor);
    expect(props.onEditorChange).toHaveBeenCalledWith('=A1*7');
    expect(props.onEditorKeyDown).toHaveBeenCalled();
    expect(props.onClick).not.toHaveBeenCalled();
    expect(screen.getByRole('gridcell').tabIndex).toBe(-1);
  });

  it('marks a cell with a description as invalid', () => {
    renderCell({ descriptionId: 'desc-B3' });
    expect(screen.getByRole('gridcell')).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByRole('gridcell')).toHaveAttribute('aria-describedby', 'desc-B3');
  });
});
