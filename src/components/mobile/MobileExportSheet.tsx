/**
 * The outcome of "Export to Excel" in the mobile viewer.
 *
 * The backend writes the file into the app's `Documents/Unicel/Exports`
 * folder, which the Files app shows under On My iPhone (or iPad) > Unicel
 * because the app shares its Documents folder. The viewer does not open a
 * share sheet itself (the opener plugin cannot preview or share a local
 * file on iOS; see D59): it says where the file is, and Files shares it.
 */

import type { ExportedFile } from '../../api/dtos';
import { MobileSheet } from './MobileSheet';

export type ExportOutcome =
  { status: 'exported'; file: ExportedFile } | { status: 'failed'; message: string };

interface MobileExportSheetProps {
  outcome: ExportOutcome;
  /** "iPhone" or "iPad", as the Files app names the device. */
  deviceName: string;
  fullScreen: boolean;
  onClose: () => void;
}

export function MobileExportSheet({
  outcome,
  deviceName,
  fullScreen,
  onClose,
}: MobileExportSheetProps) {
  const exported = outcome.status === 'exported';
  return (
    <MobileSheet
      title={exported ? 'Exported to Excel' : 'Export failed'}
      fullScreen={fullScreen}
      onDismiss={onClose}
      trailing={{ label: 'OK', onClick: onClose }}
    >
      <div className="p-4 space-y-3 text-gray-800">
        {exported ? (
          <>
            <p>
              <strong>{outcome.file.file_name}</strong> is in the Files app: On My {deviceName} ›
              Unicel › Exports.
            </p>
            <p className="text-sm text-gray-600">
              Open it from Files to share it or to open it in Excel or Numbers. Exporting this
              workbook again replaces it.
            </p>
            <p className="text-xs text-gray-500 font-mono break-all">{outcome.file.path}</p>
          </>
        ) : (
          <p role="alert">{outcome.message}</p>
        )}
      </div>
    </MobileSheet>
  );
}
