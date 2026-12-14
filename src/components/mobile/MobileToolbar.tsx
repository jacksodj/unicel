/**
 * The mobile viewer's toolbar: the file name, the sheet selector, the
 * display mode (As Entered / Metric / Imperial) and the "More" menu.
 *
 * On a narrow screen (an iPhone upright) the display mode takes a second
 * row; from 640 points wide (an iPhone on its side, any iPad) everything
 * fits on one. It keeps clear of the notch and rounded corners
 * (safe-area insets).
 */

import { useState } from 'react';
import type { DisplayMode } from '../../api/dtos';
import { DisplayModeControl } from './DisplayModeControl';
import { MobileActionsMenu, type MobileAction } from './MobileActionsMenu';

interface MobileToolbarProps {
  fileName?: string;
  sheetNames: string[];
  currentSheetIndex: number;
  onSheetChange: (index: number) => void;
  displayMode: DisplayMode;
  onDisplayModeChange: (mode: DisplayMode) => void;
  /** The entries of the "More" menu. */
  actions: MobileAction[];
}

export function MobileToolbar({
  fileName = 'Untitled',
  sheetNames,
  currentSheetIndex,
  onSheetChange,
  displayMode,
  onDisplayModeChange,
  actions,
}: MobileToolbarProps) {
  const [showSheetSelector, setShowSheetSelector] = useState(false);

  const handleSheetSelect = (index: number) => {
    onSheetChange(index);
    setShowSheetSelector(false);
  };

  return (
    <>
      <div
        className="flex flex-wrap sm:flex-nowrap items-center gap-x-2 gap-y-1 bg-white border-b shadow-sm relative z-20 pb-1.5"
        style={{
          paddingTop: 'calc(env(safe-area-inset-top) + 0.25rem)',
          paddingLeft: 'calc(env(safe-area-inset-left) + 0.75rem)',
          paddingRight: 'calc(env(safe-area-inset-right) + 0.75rem)',
        }}
      >
        {/* File name and sheet selector */}
        <div className="flex-1 min-w-0 flex items-center gap-2">
          <h1 className="font-semibold text-gray-900 truncate text-base">{fileName}</h1>
          <button
            type="button"
            onClick={() => setShowSheetSelector(!showSheetSelector)}
            className="flex items-center text-sm text-gray-600 shrink-0"
            style={{ minHeight: 44 }}
            aria-expanded={showSheetSelector}
          >
            <span className="truncate max-w-[120px]">{sheetNames[currentSheetIndex]}</span>
            <svg
              className={`w-4 h-4 ml-1 transition-transform ${showSheetSelector ? 'rotate-180' : ''}`}
              fill="none"
              stroke="currentColor"
              viewBox="0 0 24 24"
              aria-hidden="true"
            >
              <path
                strokeLinecap="round"
                strokeLinejoin="round"
                strokeWidth={2}
                d="M19 9l-7 7-7-7"
              />
            </svg>
          </button>
        </div>

        <div className="order-last sm:order-none basis-full sm:basis-auto">
          <DisplayModeControl displayMode={displayMode} onChange={onDisplayModeChange} />
        </div>

        <MobileActionsMenu actions={actions} />
      </div>

      {/* Sheet selector dropdown */}
      {showSheetSelector && (
        <>
          <div
            className="fixed inset-0 bg-black bg-opacity-25 z-30"
            onClick={() => setShowSheetSelector(false)}
          />
          <div
            className="absolute top-20 bg-white rounded-lg shadow-2xl border border-gray-200 z-40 max-h-64 overflow-y-auto"
            style={{
              left: 'calc(env(safe-area-inset-left) + 1rem)',
              right: 'calc(env(safe-area-inset-right) + 1rem)',
            }}
          >
            {sheetNames.map((name, index) => (
              <button
                key={index}
                type="button"
                aria-current={index === currentSheetIndex || undefined}
                onClick={() => handleSheetSelect(index)}
                className={`w-full px-4 py-3 text-left border-b border-gray-100 last:border-b-0 active:bg-gray-100 transition-colors ${
                  index === currentSheetIndex
                    ? 'bg-blue-50 text-blue-600 font-semibold'
                    : 'text-gray-900'
                }`}
                style={{ minHeight: 44 }}
              >
                <div className="flex items-center justify-between">
                  <span>{name}</span>
                  {index === currentSheetIndex && (
                    <svg className="w-5 h-5 text-blue-600" fill="currentColor" viewBox="0 0 20 20">
                      <path
                        fillRule="evenodd"
                        d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z"
                        clipRule="evenodd"
                      />
                    </svg>
                  )}
                </div>
              </button>
            ))}
          </div>
        </>
      )}
    </>
  );
}
