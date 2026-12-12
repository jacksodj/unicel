import { describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import SheetTabs, { type SheetTabsProps } from './SheetTabs';

function renderTabs(overrides: Partial<SheetTabsProps['sheets']> = {}) {
  const sheets: SheetTabsProps['sheets'] = {
    sheetNames: ['One', 'Two'],
    activeSheetIndex: 0,
    renamingIndex: null,
    renameValue: '',
    setRenameValue: vi.fn(),
    change: vi.fn(),
    add: vi.fn(),
    remove: vi.fn(),
    startRename: vi.fn(),
    commitRename: vi.fn(),
    cancelRename: vi.fn(),
    ...overrides,
  };
  render(<SheetTabs sheets={sheets} />);
  return sheets;
}

describe('SheetTabs', () => {
  it('shows a sheet on click and starts renaming it on double-click', () => {
    const sheets = renderTabs();
    fireEvent.click(screen.getByRole('button', { name: /^Two/ }));
    expect(sheets.change).toHaveBeenCalledWith(1);
    fireEvent.doubleClick(screen.getByRole('button', { name: /^Two/ }));
    expect(sheets.startRename).toHaveBeenCalledWith(1, 'Two');
  });

  it('deletes a sheet without also switching to it', () => {
    const sheets = renderTabs();
    fireEvent.click(screen.getByLabelText('Delete sheet Two'));
    expect(sheets.remove).toHaveBeenCalledWith(1, 'Two');
    expect(sheets.change).not.toHaveBeenCalled();
  });

  it('offers no delete for the only sheet', () => {
    renderTabs({ sheetNames: ['Only'] });
    expect(screen.queryByLabelText(/^Delete sheet/)).not.toBeInTheDocument();
  });

  it('adds a sheet', () => {
    const sheets = renderTabs();
    fireEvent.click(screen.getByRole('button', { name: 'Add new sheet' }));
    expect(sheets.add).toHaveBeenCalled();
  });

  it('renames in place: Enter commits, Escape and blur cancel', () => {
    const sheets = renderTabs({ renamingIndex: 1, renameValue: 'Second' });
    const input = screen.getByDisplayValue('Second');
    fireEvent.change(input, { target: { value: 'Two!' } });
    expect(sheets.setRenameValue).toHaveBeenCalledWith('Two!');
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(sheets.commitRename).toHaveBeenCalled();
    fireEvent.keyDown(input, { key: 'Escape' });
    fireEvent.blur(input);
    expect(sheets.cancelRename).toHaveBeenCalledTimes(2);
  });
});
