/**
 * A modal sheet for the mobile viewer: full screen on an iPhone, a centred
 * card on an iPad (where a full-screen form would be needlessly wide).
 * Either way it keeps clear of the notch, the home indicator and the
 * rounded corners (safe-area insets), in both orientations.
 *
 * The header has the title and up to two actions (Cancel on the left, the
 * main action on the right, as iOS sheets do); the body scrolls.
 */

import { useEffect, useId, type ReactNode } from 'react';

/** A header button: at least 44 x 44 points, as Apple's guidelines ask. */
export const TOUCH_TARGET = { minWidth: 44, minHeight: 44 } as const;

interface SheetAction {
  label: string;
  onClick: () => void;
  disabled?: boolean;
}

interface MobileSheetProps {
  title: string;
  /** Full screen (iPhone) or a centred card (iPad). */
  fullScreen: boolean;
  /** Called on Escape and on a tap outside the card. */
  onDismiss: () => void;
  /** The left header button (Cancel, Close). */
  leading?: SheetAction;
  /** The right header button (Apply, Done, OK). */
  trailing?: SheetAction;
  /** A busy sheet (still loading) says so to assistive technology. */
  busy?: boolean;
  children: ReactNode;
}

function HeaderButton({ action, primary }: { action: SheetAction; primary?: boolean }) {
  return (
    <button
      type="button"
      onClick={action.onClick}
      disabled={action.disabled}
      className={`px-2 text-base rounded-lg active:bg-gray-100 disabled:text-gray-400 ${
        primary ? 'font-semibold text-blue-600' : 'text-blue-600'
      }`}
      style={TOUCH_TARGET}
    >
      {action.label}
    </button>
  );
}

export function MobileSheet({
  title,
  fullScreen,
  onDismiss,
  leading,
  trailing,
  busy,
  children,
}: MobileSheetProps) {
  const titleId = useId();

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onDismiss();
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [onDismiss]);

  const safeArea = {
    paddingTop: fullScreen ? 'env(safe-area-inset-top)' : undefined,
    paddingBottom: 'env(safe-area-inset-bottom)',
    paddingLeft: 'env(safe-area-inset-left)',
    paddingRight: 'env(safe-area-inset-right)',
  };

  return (
    <div
      className={`fixed inset-0 z-50 flex ${
        fullScreen ? 'bg-white' : 'items-center justify-center bg-black/40 p-6'
      }`}
      style={fullScreen ? undefined : safeArea}
      onClick={fullScreen ? undefined : onDismiss}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-busy={busy || undefined}
        className={`flex flex-col bg-white ${
          fullScreen ? 'w-full h-full' : 'w-full max-w-2xl max-h-full rounded-2xl shadow-2xl'
        }`}
        style={fullScreen ? safeArea : undefined}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center gap-2 px-2 py-1 border-b border-gray-200">
          <div className="flex-1 flex justify-start">
            {leading && <HeaderButton action={leading} />}
          </div>
          <h2 id={titleId} className="text-base font-semibold text-gray-900 text-center truncate">
            {title}
          </h2>
          <div className="flex-1 flex justify-end">
            {trailing && <HeaderButton action={trailing} primary />}
          </div>
        </div>
        <div className="flex-1 overflow-y-auto overscroll-contain">{children}</div>
      </div>
    </div>
  );
}
