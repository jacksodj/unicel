import { useEffect, useId, useRef } from 'react';
import type { LoadWarning } from '../api/tauri';
import { warningLocation } from '../lib/loadWarnings';

interface LoadWarningsDialogProps {
  warnings: LoadWarning[];
  onClose: () => void;
}

/**
 * Lists what the last file load could not read as written. Saving the
 * workbook would make those losses permanent, so the user is told up front.
 */
export default function LoadWarningsDialog({ warnings, onClose }: LoadWarningsDialogProps) {
  const titleId = useId();
  const descriptionId = useId();
  const closeButtonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    closeButtonRef.current?.focus();

    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        onClose();
      }
    };

    document.addEventListener('keydown', handleEscape);
    return () => document.removeEventListener('keydown', handleEscape);
  }, [onClose]);

  return (
    <div className="fixed inset-0 bg-black bg-opacity-30 flex items-center justify-center z-50">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={descriptionId}
        className="bg-white rounded-lg shadow-xl max-w-2xl w-full mx-4 max-h-[80vh] flex flex-col"
      >
        <div className="px-6 py-4 border-b border-gray-200">
          <h2 id={titleId} className="text-lg font-semibold text-gray-900">
            Some of this file could not be loaded
          </h2>
          <p id={descriptionId} className="text-sm text-gray-600 mt-1">
            {warnings.length === 1 ? 'One item was' : `${warnings.length} items were`} skipped or
            changed while loading. Saving the workbook will keep these changes.
          </p>
        </div>
        <ul className="flex-1 overflow-y-auto px-6 py-4 space-y-2">
          {warnings.map((warning, index) => {
            const location = warningLocation(warning);
            return (
              <li
                key={index}
                className="text-sm bg-orange-50 border border-orange-200 rounded px-3 py-2 text-gray-800"
              >
                {location && <span className="font-mono font-semibold mr-2">{location}</span>}
                <span>{warning.message}</span>
              </li>
            );
          })}
        </ul>
        <div className="px-6 py-4 border-t border-gray-200 flex justify-end">
          <button
            ref={closeButtonRef}
            className="px-4 py-2 bg-blue-600 text-white rounded hover:bg-blue-700"
            onClick={onClose}
          >
            OK
          </button>
        </div>
      </div>
    </div>
  );
}
