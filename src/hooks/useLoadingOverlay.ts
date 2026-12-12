import { useState } from 'react';

export interface LoadingOverlay {
  isLoading: boolean;
  message: string;
  /** Cover the window with a spinner and this message. */
  show: (message: string) => void;
  hide: () => void;
}

/**
 * The full-window "working" overlay shown during slow commands (open,
 * save, export, row and column edits). Owns whether it shows and its text.
 */
export function useLoadingOverlay(): LoadingOverlay {
  const [isLoading, setIsLoading] = useState(false);
  const [message, setMessage] = useState('Loading...');

  const show = (text: string) => {
    setMessage(text);
    setIsLoading(true);
  };

  const hide = () => setIsLoading(false);

  return { isLoading, message, show, hide };
}
