import { useCallback, useState } from 'react';

export type ToastType = 'info' | 'success' | 'warning' | 'error';

export interface ToastMessage {
  id: string;
  message: string;
  type?: ToastType;
}

/** Show a toast; `type` defaults to `'info'`. Stable across renders. */
export type AddToast = (message: string, type?: ToastType) => void;

export interface Toasts {
  toasts: ToastMessage[];
  addToast: AddToast;
  removeToast: (id: string) => void;
}

/**
 * The notifications shown in the corner. Owns the list; `ToastContainer`
 * shows it and each toast dismisses itself after a few seconds.
 */
export function useToasts(): Toasts {
  const [toasts, setToasts] = useState<ToastMessage[]>([]);

  const addToast = useCallback<AddToast>((message, type = 'info') => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, message, type }]);
  }, []);

  const removeToast = (id: string) => {
    setToasts((prev) => prev.filter((toast) => toast.id !== id));
  };

  return { toasts, addToast, removeToast };
}
