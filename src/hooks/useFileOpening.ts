/**
 * Hook to handle file opening from external sources
 * (Messages, Email, Files app, etc.)
 *
 * Two routes bring a workbook in on iOS:
 * - the app is asked to open a file: the backend stages it and sends its
 *   path in the `ios-open-files` event (`platform::ios::open_urls` in src-tauri);
 * - a file shared with the app waits in its Inbox: the backend imports it
 *   when asked (`import_ios_pending_documents`), at start and whenever the
 *   app comes back to the foreground.
 */

import { useEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { tauriApi } from '../api/tauri';

/** The event the backend sends with the paths of workbooks opened with the app. */
export const OPEN_FILES_EVENT = 'ios-open-files';

interface FileOpeningOptions {
  onFileOpen: (path: string) => Promise<void>;
}

export function useFileOpening({ onFileOpen }: FileOpeningOptions) {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    const processed = new Set<string>();
    let cancelled = false;

    /** Open the first workbook among `paths` not opened before. */
    const openFirst = async (paths: string[]) => {
      const file = paths.find(
        (path) => path && path.toLowerCase().endsWith('.usheet') && !processed.has(path)
      );
      if (!file || cancelled) return;
      processed.add(file);
      await onFileOpen(file);
    };

    const importPending = async () => {
      try {
        const files = await tauriApi.importIosPendingDocuments();
        if (files.length > 0) {
          await openFirst(files);
        }
      } catch (error) {
        console.error('Failed to import pending iOS documents:', error);
      }
    };

    listen<string[]>(OPEN_FILES_EVENT, (event) => openFirst(event.payload))
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((error) => console.error('Failed to set up file opening listener:', error));

    importPending();

    const handleVisibility = () => {
      if (document.visibilityState === 'visible') {
        importPending();
      }
    };

    document.addEventListener('visibilitychange', handleVisibility);

    return () => {
      cancelled = true;
      document.removeEventListener('visibilitychange', handleVisibility);
      unlisten?.();
    };
  }, [onFileOpen]);
}
