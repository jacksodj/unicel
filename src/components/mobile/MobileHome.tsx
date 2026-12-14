/**
 * The mobile viewer's start screen (open a file, open an example, report a
 * problem) and the screen shown when a file could not be opened.
 */

import { useState } from 'react';
import { FilePicker } from './FilePicker';
import { ExamplePicker } from './ExamplePicker';
import { TOUCH_TARGET } from './MobileSheet';

interface MobileHomeProps {
  /** "iPhone" or "iPad". */
  deviceName: string;
  onOpen: (path: string) => Promise<void>;
  onError: (message: string) => void;
  onReportBug: () => void;
}

export function MobileHome({ deviceName, onOpen, onError, onReportBug }: MobileHomeProps) {
  const [showExamplePicker, setShowExamplePicker] = useState(false);

  return (
    <div
      className="flex items-center justify-center min-h-screen bg-gray-50 p-4"
      style={{
        paddingTop: 'calc(env(safe-area-inset-top) + 1rem)',
        paddingBottom: 'calc(env(safe-area-inset-bottom) + 1rem)',
      }}
    >
      <div className="text-center max-w-md w-full">
        <div className="mb-8">
          <h1 className="text-4xl md:text-5xl font-bold mb-2 text-gray-900">Unicel</h1>
          <p className="text-gray-600 text-base md:text-lg">Unit-aware spreadsheet viewer</p>
        </div>

        <div className="space-y-3">
          <FilePicker onFileSelected={onOpen} onError={onError} />

          <button
            type="button"
            onClick={() => setShowExamplePicker(true)}
            className="flex items-center justify-center gap-2 w-full px-4 py-2 bg-gray-100 text-gray-700 rounded-lg active:bg-gray-200"
            style={TOUCH_TARGET}
          >
            <svg className="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path
                strokeLinecap="round"
                strokeLinejoin="round"
                strokeWidth={2}
                d="M12 6.253v13m0-13C10.832 5.477 9.246 5 7.5 5S4.168 5.477 3 6.253v13C4.168 18.477 5.754 18 7.5 18s3.332.477 4.5 1.253m0-13C13.168 5.477 14.754 5 16.5 5c1.747 0 3.332.477 4.5 1.253v13C19.832 18.477 18.247 18 16.5 18c-1.746 0-3.332.477-4.5 1.253"
              />
            </svg>
            <span>Open Example</span>
          </button>

          <button
            type="button"
            onClick={onReportBug}
            className="flex items-center justify-center gap-2 w-full px-4 py-2 border border-blue-500 text-blue-600 rounded-lg active:bg-blue-50"
            style={TOUCH_TARGET}
          >
            <span>Report a Problem</span>
          </button>
        </div>

        <p className="mt-6 text-xs text-gray-500">{deviceName} • Read-only viewer</p>
      </div>

      {showExamplePicker && (
        <ExamplePicker
          onExampleSelected={async (path) => {
            await onOpen(path);
            setShowExamplePicker(false);
          }}
          onClose={() => setShowExamplePicker(false)}
        />
      )}
    </div>
  );
}

/** A file could not be opened: the backend's message and a way back. */
export function MobileOpenError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex items-center justify-center min-h-screen bg-gray-50 p-4">
      <div className="max-w-md w-full bg-white rounded-lg shadow-lg p-6">
        <h2 className="text-xl font-bold text-center mb-2">Failed to load file</h2>
        <p className="text-gray-600 text-center mb-4">{message}</p>
        <button
          type="button"
          onClick={onRetry}
          className="w-full py-3 px-4 bg-blue-500 text-white rounded-lg active:bg-blue-600"
          style={TOUCH_TARGET}
        >
          Try Another File
        </button>
      </div>
    </div>
  );
}
