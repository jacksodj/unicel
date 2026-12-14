/**
 * What the last file load could not read as written, in the mobile viewer:
 * the same title, summary and items as the desktop's `LoadWarningsDialog`
 * (wording from `lib/loadWarnings`). The viewer cannot save, so the
 * desktop's "Saving the workbook will keep these changes" is left out.
 */

import type { LoadWarning } from '../../api/dtos';
import { LOAD_WARNINGS_TITLE, loadWarningsSummary, warningLocation } from '../../lib/loadWarnings';
import { MobileSheet } from './MobileSheet';

interface MobileLoadWarningsSheetProps {
  warnings: LoadWarning[];
  fullScreen: boolean;
  onClose: () => void;
}

export function MobileLoadWarningsSheet({
  warnings,
  fullScreen,
  onClose,
}: MobileLoadWarningsSheetProps) {
  return (
    <MobileSheet
      title={LOAD_WARNINGS_TITLE}
      fullScreen={fullScreen}
      onDismiss={onClose}
      trailing={{ label: 'OK', onClick: onClose }}
    >
      <p className="px-4 pt-4 text-sm text-gray-600">{loadWarningsSummary(warnings.length)}</p>
      <ul className="px-4 py-4 space-y-2">
        {warnings.map((warning, index) => {
          const location = warningLocation(warning);
          return (
            <li
              key={index}
              className="text-sm bg-orange-50 border border-orange-200 rounded-lg px-3 py-2 text-gray-800"
            >
              {location && <span className="font-mono font-semibold mr-2">{location}</span>}
              <span>{warning.message}</span>
            </li>
          );
        })}
      </ul>
    </MobileSheet>
  );
}
