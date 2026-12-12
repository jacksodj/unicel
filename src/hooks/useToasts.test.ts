import { describe, expect, it } from 'vitest';
import { act, renderHook } from '@testing-library/react';
import { useToasts } from './useToasts';
import { useLoadingOverlay } from './useLoadingOverlay';

describe('useToasts', () => {
  it('adds toasts with info as the default type and removes them by id', () => {
    const { result } = renderHook(() => useToasts());
    act(() => result.current.addToast('Saved', 'success'));
    expect(result.current.toasts).toEqual([
      { id: expect.any(String), message: 'Saved', type: 'success' },
    ]);
    const addToast = result.current.addToast;

    const id = result.current.toasts[0]!.id;
    act(() => result.current.removeToast(id));
    expect(result.current.toasts).toEqual([]);

    act(() => result.current.addToast('Hello'));
    expect(result.current.toasts[0]).toMatchObject({ message: 'Hello', type: 'info' });
    // Stable, so effects that depend on it do not re-run.
    expect(result.current.addToast).toBe(addToast);
  });
});

describe('useLoadingOverlay', () => {
  it('shows a message and hides', () => {
    const { result } = renderHook(() => useLoadingOverlay());
    expect(result.current.isLoading).toBe(false);
    act(() => result.current.show('Saving workbook...'));
    expect(result.current).toMatchObject({ isLoading: true, message: 'Saving workbook...' });
    act(() => result.current.hide());
    expect(result.current.isLoading).toBe(false);
  });
});
