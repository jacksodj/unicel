import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import FormulaBar, { type FormulaBarProps } from './FormulaBar';

function renderBar(overrides: Partial<FormulaBarProps> = {}) {
  const props: FormulaBarProps = {
    selectedCell: { col: 'B', row: 2 },
    cellName: {
      name: null,
      isEditing: false,
      editValue: '',
      setEditValue: vi.fn(),
      startEditing: vi.fn(),
      cancel: vi.fn(),
    },
    onSaveName: vi.fn(),
    value: '5 m',
    onChange: vi.fn(),
    onCommit: vi.fn(),
    ...overrides,
  };
  render(<FormulaBar {...props} />);
  return props;
}

describe('FormulaBar', () => {
  it('is disabled with no cell selected and shows no name box', () => {
    renderBar({ selectedCell: null, value: '' });
    expect(screen.getByPlaceholderText('Select a cell to edit...')).toBeDisabled();
    expect(screen.queryByTitle('Click to edit named range')).not.toBeInTheDocument();
  });

  it('shows the cell’s name, or its address, and edits it on click', () => {
    const props = renderBar();
    const box = screen.getByTitle('Click to edit named range');
    expect(box).toHaveTextContent('B2');
    fireEvent.click(box);
    expect(props.cellName.startEditing).toHaveBeenCalled();
  });

  it('saves the name on Enter or blur and cancels on Escape', () => {
    const props = renderBar({
      cellName: {
        name: 'price',
        isEditing: true,
        editValue: 'cost',
        setEditValue: vi.fn(),
        startEditing: vi.fn(),
        cancel: vi.fn(),
      },
    });
    const input = screen.getByDisplayValue('cost');
    expect(input).toHaveAttribute('placeholder', 'B2');
    fireEvent.change(input, { target: { value: 'costs' } });
    expect(props.cellName.setEditValue).toHaveBeenCalledWith('costs');
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.keyDown(input, { key: 'Escape' });
    fireEvent.blur(input);
    expect(props.onSaveName).toHaveBeenCalledTimes(2);
    expect(props.cellName.cancel).toHaveBeenCalledTimes(1);
  });

  it('reports typing and commits on Enter', () => {
    const props = renderBar();
    const bar = screen.getByPlaceholderText('Select a cell to edit...');
    expect(bar).toHaveValue('5 m');
    fireEvent.change(bar, { target: { value: '6 m' } });
    expect(props.onChange).toHaveBeenCalledWith('6 m');
    fireEvent.keyDown(bar, { key: 'Enter' });
    expect(props.onCommit).toHaveBeenCalled();
  });
});
