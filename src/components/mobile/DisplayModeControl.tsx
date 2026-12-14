/**
 * The display mode switch of the mobile toolbar: As Entered, Metric and
 * Imperial as a segmented control, as the desktop ribbon offers them.
 */

import type { DisplayMode } from '../../api/dtos';

const MODES: ReadonlyArray<{ mode: DisplayMode; label: string }> = [
  { mode: 'AsEntered', label: 'As Entered' },
  { mode: 'Metric', label: 'Metric' },
  { mode: 'Imperial', label: 'Imperial' },
];

interface DisplayModeControlProps {
  displayMode: DisplayMode;
  onChange: (mode: DisplayMode) => void;
}

export function DisplayModeControl({ displayMode, onChange }: DisplayModeControlProps) {
  return (
    <div
      role="radiogroup"
      aria-label="Display units"
      className="flex w-full sm:w-auto rounded-lg bg-gray-100 p-0.5"
    >
      {MODES.map(({ mode, label }) => {
        const selected = mode === displayMode;
        return (
          <button
            key={mode}
            type="button"
            role="radio"
            aria-checked={selected}
            onClick={() => {
              if (!selected) onChange(mode);
            }}
            className={`flex-1 sm:flex-none px-3 text-sm font-medium rounded-md whitespace-nowrap transition-colors ${
              selected ? 'bg-white text-blue-600 shadow-sm' : 'text-gray-700 active:bg-gray-200'
            }`}
            style={{ minHeight: 44, minWidth: 44 }}
          >
            {label}
          </button>
        );
      })}
    </div>
  );
}
