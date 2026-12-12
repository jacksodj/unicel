import { describe, expect, it, vi } from 'vitest';
import { act, render, renderHook } from '@testing-library/react';
import { useRef } from 'react';
import { useGridSelection } from './useGridSelection';
import type { CellAddress } from '../types/workbook';

describe('useGridSelection', () => {
  it('follows the owner’s selection and can move ahead of it', () => {
    const container = { current: null };
    const { result, rerender } = renderHook(
      ({ selected }: { selected: CellAddress | null }) =>
        useGridSelection(selected, null, container),
      { initialProps: { selected: { col: 'A', row: 1 } as CellAddress | null } }
    );
    expect(result.current.localSelectedCell).toEqual({ col: 'A', row: 1 });

    act(() => result.current.setLocalSelectedCell({ col: 'B', row: 1 }));
    expect(result.current.localSelectedCell).toEqual({ col: 'B', row: 1 });
    expect(result.current.selectedCellRef.current).toEqual({ col: 'A', row: 1 });

    rerender({ selected: { col: 'C', row: 4 } });
    expect(result.current.localSelectedCell).toEqual({ col: 'C', row: 4 });
    expect(result.current.selectedCellRef.current).toEqual({ col: 'C', row: 4 });
    rerender({ selected: null });
    expect(result.current.localSelectedCell).toBeNull();
  });

  it('scrolls the selected cell into view and keeps focus on it', () => {
    const scrolled = vi.spyOn(Element.prototype, 'scrollIntoView');
    function Cells({ selected }: { selected: CellAddress }) {
      const ref = useRef<HTMLDivElement>(null);
      useGridSelection(selected, null, ref);
      return (
        <div ref={ref}>
          {['A1', 'A2'].map((a) => (
            <span key={a} data-cell={a} tabIndex={-1} />
          ))}
        </div>
      );
    }
    const { rerender } = render(<Cells selected={{ col: 'A', row: 1 }} />);
    const a1 = document.querySelector<HTMLElement>('[data-cell="A1"]')!;
    expect(scrolled).toHaveBeenCalled();
    // Focus was nowhere (the body), so it lands on the selected cell.
    expect(document.activeElement).toBe(a1);

    rerender(<Cells selected={{ col: 'A', row: 2 }} />);
    expect(document.activeElement).toBe(document.querySelector('[data-cell="A2"]'));
    scrolled.mockRestore();
  });
});
