import { useState } from 'react';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { AddToast } from './useToasts';
import type { LoadingOverlay } from './useLoadingOverlay';
import type { ShownSheet } from './useWorkbookView';

/** A column or row the user asked to delete, waiting for confirmation. */
export type PendingDelete =
  { type: 'column'; identifier: string } | { type: 'row'; identifier: number };

export interface StructureEditsOptions {
  /** The sheet shown; rows and columns are inserted and deleted on it. */
  activeSheetIndex: number;
  reload: (sheetIndex?: number) => Promise<ShownSheet | null>;
  addToast: AddToast;
  overlay: Pick<LoadingOverlay, 'show' | 'hide'>;
}

export interface StructureEdits {
  insertColumnBefore: (col: string) => Promise<void>;
  insertColumnAfter: (col: string) => Promise<void>;
  insertRowBefore: (row: number) => Promise<void>;
  insertRowAfter: (row: number) => Promise<void>;
  /** Ask to delete a column (the confirmation dialog opens). */
  requestDeleteColumn: (col: string) => void;
  /** Ask to delete a row (the confirmation dialog opens). */
  requestDeleteRow: (row: number) => void;
  /** The deletion awaiting confirmation, if any. */
  pendingDelete: PendingDelete | null;
  confirmDelete: () => Promise<void>;
  cancelDelete: () => void;
}

/**
 * Inserting and deleting rows and columns on the sheet shown, from the
 * header context menus. Owns the deletion waiting for confirmation.
 */
export function useStructureEdits({
  activeSheetIndex,
  reload,
  addToast,
  overlay,
}: StructureEditsOptions): StructureEdits {
  const [pendingDelete, setPendingDelete] = useState<PendingDelete | null>(null);

  /** Run one insert with the overlay up, reload, and report it. */
  const insert = async (
    loading: string,
    run: () => Promise<void>,
    success: string,
    failure: string
  ) => {
    try {
      overlay.show(loading);
      await run();
      await reload(activeSheetIndex);
      addToast(success, 'success');
    } catch (error) {
      addToast(`${failure}: ${errorMessage(error)}`, 'error');
    } finally {
      overlay.hide();
    }
  };

  const insertColumnBefore = (col: string) =>
    insert(
      'Inserting column...',
      () => tauriApi.insertColumnBefore(col, activeSheetIndex),
      `Column inserted before ${col}`,
      'Failed to insert column'
    );

  const insertColumnAfter = (col: string) =>
    insert(
      'Inserting column...',
      () => tauriApi.insertColumnAfter(col, activeSheetIndex),
      `Column inserted after ${col}`,
      'Failed to insert column'
    );

  const insertRowBefore = (row: number) =>
    insert(
      'Inserting row...',
      () => tauriApi.insertRowBefore(row, activeSheetIndex),
      `Row inserted before ${row}`,
      'Failed to insert row'
    );

  const insertRowAfter = (row: number) =>
    insert(
      'Inserting row...',
      () => tauriApi.insertRowAfter(row, activeSheetIndex),
      `Row inserted after ${row}`,
      'Failed to insert row'
    );

  const confirmDelete = async () => {
    if (!pendingDelete) return;

    try {
      overlay.show(`Deleting ${pendingDelete.type === 'column' ? 'column' : 'row'}...`);

      if (pendingDelete.type === 'column') {
        await tauriApi.deleteColumn(pendingDelete.identifier, activeSheetIndex);
        addToast(`Column ${pendingDelete.identifier} deleted`, 'success');
      } else {
        await tauriApi.deleteRow(pendingDelete.identifier, activeSheetIndex);
        addToast(`Row ${pendingDelete.identifier} deleted`, 'success');
      }

      await reload(activeSheetIndex);
      setPendingDelete(null);
    } catch (error) {
      addToast(`Failed to delete: ${errorMessage(error)}`, 'error');
      setPendingDelete(null);
    } finally {
      overlay.hide();
    }
  };

  return {
    insertColumnBefore,
    insertColumnAfter,
    insertRowBefore,
    insertRowAfter,
    requestDeleteColumn: (col) => setPendingDelete({ type: 'column', identifier: col }),
    requestDeleteRow: (row) => setPendingDelete({ type: 'row', identifier: row }),
    pendingDelete,
    confirmDelete,
    cancelDelete: () => setPendingDelete(null),
  };
}
