/**
 * The "More" menu of the mobile toolbar: unit preferences, Excel export,
 * the load warnings (when there are any) and bug reports.
 */

import { useState } from 'react';
import { TOUCH_TARGET } from './MobileSheet';

export interface MobileAction {
  label: string;
  onSelect: () => void;
  disabled?: boolean;
}

export function MobileActionsMenu({ actions }: { actions: MobileAction[] }) {
  const [open, setOpen] = useState(false);

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        aria-label="More actions"
        aria-haspopup="menu"
        aria-expanded={open}
        className="flex items-center justify-center rounded-lg text-blue-600 active:bg-blue-50"
        style={TOUCH_TARGET}
      >
        <svg className="w-6 h-6" fill="currentColor" viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="5" cy="12" r="2" />
          <circle cx="12" cy="12" r="2" />
          <circle cx="19" cy="12" r="2" />
        </svg>
      </button>

      {open && (
        <>
          <div className="fixed inset-0 z-30" onClick={() => setOpen(false)} />
          <div
            role="menu"
            className="absolute right-0 top-full mt-1 z-40 w-64 max-w-[80vw] bg-white rounded-xl shadow-2xl border border-gray-200 overflow-hidden"
          >
            {actions.map((action) => (
              <button
                key={action.label}
                type="button"
                role="menuitem"
                disabled={action.disabled}
                onClick={() => {
                  setOpen(false);
                  action.onSelect();
                }}
                className="w-full px-4 text-left text-base text-gray-900 border-b border-gray-100 last:border-b-0 active:bg-gray-100 disabled:text-gray-400"
                style={{ minHeight: 48 }}
              >
                {action.label}
              </button>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
