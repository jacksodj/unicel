/**
 * Short notices in the mobile viewer ("Display mode changed to Metric"),
 * from `useToasts`: shown above the home indicator, each dismissed by a
 * tap or after a few seconds.
 */

import { useEffect } from 'react';
import type { ToastMessage } from '../../hooks/useToasts';
import { TOUCH_TARGET } from './MobileSheet';

const DURATION_MS = 4000;

const COLOURS = {
  info: 'bg-gray-800',
  success: 'bg-green-600',
  warning: 'bg-orange-600',
  error: 'bg-red-600',
} as const;

function MobileToast({ toast, onRemove }: { toast: ToastMessage; onRemove: () => void }) {
  useEffect(() => {
    const timer = setTimeout(onRemove, DURATION_MS);
    return () => clearTimeout(timer);
  }, [onRemove]);

  const type = toast.type ?? 'info';
  return (
    <div
      role={type === 'error' ? 'alert' : 'status'}
      className={`flex items-center gap-2 pl-4 rounded-xl shadow-lg text-white text-sm ${COLOURS[type]}`}
    >
      <span className="flex-1 py-2">{toast.message}</span>
      <button
        type="button"
        onClick={onRemove}
        aria-label="Dismiss notification"
        className="text-lg font-bold"
        style={TOUCH_TARGET}
      >
        ×
      </button>
    </div>
  );
}

interface MobileToastsProps {
  toasts: ToastMessage[];
  onRemove: (id: string) => void;
}

export function MobileToasts({ toasts, onRemove }: MobileToastsProps) {
  if (toasts.length === 0) return null;
  return (
    <div
      className="fixed inset-x-0 bottom-0 z-40 flex flex-col items-center gap-2 px-4 pointer-events-none"
      style={{
        paddingBottom: 'calc(env(safe-area-inset-bottom) + 3.5rem)',
        paddingLeft: 'calc(env(safe-area-inset-left) + 1rem)',
        paddingRight: 'calc(env(safe-area-inset-right) + 1rem)',
      }}
    >
      {toasts.map((toast) => (
        <div key={toast.id} className="w-full max-w-md pointer-events-auto">
          <MobileToast toast={toast} onRemove={() => onRemove(toast.id)} />
        </div>
      ))}
    </div>
  );
}
