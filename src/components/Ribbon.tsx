import { useState, useEffect } from 'react';
import { tauriApi } from '../api/tauri';
import type { HistoryState } from '../api/tauri';
import { errorMessage } from '../api/errors';
import type { DisplayMode } from '../types/workbook';

interface RibbonProps {
  displayMode: DisplayMode;
  onDisplayModeChange: (mode: DisplayMode) => void;
  onNew: () => void;
  onOpen: () => void;
  onOpenRecent?: (path: string) => void;
  onSave: () => void;
  onSaveAs: () => void;
  onOpenPreferences: () => void;
  onOpenNamedRanges?: () => void;
  onDebugExport?: () => void;
  onExportExcel?: () => void;
  onOpenExampleDialog?: () => void;
  isDirty?: boolean;
  /** What Undo and Redo would do; both are disabled without it. */
  historyState?: HistoryState;
  onUndo?: () => void;
  onRedo?: () => void;
}

export default function Ribbon({
  displayMode,
  onDisplayModeChange,
  onNew,
  onOpen,
  onOpenRecent,
  onSave,
  onSaveAs,
  onOpenPreferences,
  onOpenNamedRanges,
  onDebugExport,
  onExportExcel,
  onOpenExampleDialog,
  isDirty = false,
  historyState,
  onUndo,
  onRedo,
}: RibbonProps) {
  const [showFileMenu, setShowFileMenu] = useState(false);
  const [recentFiles, setRecentFiles] = useState<string[]>([]);

  const displayModeOptions = [
    { value: 'AsEntered' as const, label: 'As Entered', icon: '✏️' },
    { value: 'Metric' as const, label: 'Metric', icon: '🌍' },
    { value: 'Imperial' as const, label: 'Imperial', icon: '🇺🇸' },
  ];

  // Fetch recent files when file menu opens
  useEffect(() => {
    if (showFileMenu) {
      tauriApi
        .getRecentFiles()
        .then(setRecentFiles)
        .catch((error) => {
          console.error('Failed to fetch recent files:', errorMessage(error));
          setRecentFiles([]);
        });
    }
  }, [showFileMenu]);

  const canUndo = Boolean(historyState?.can_undo && onUndo);
  const canRedo = Boolean(historyState?.can_redo && onRedo);
  const historyButtonClass = (enabled: boolean) =>
    `px-3 py-1 bg-white border border-gray-300 rounded text-sm ${
      enabled ? 'hover:bg-gray-50' : 'opacity-50 cursor-not-allowed'
    }`;

  // Extract filename from full path
  const getFilename = (path: string): string => {
    const parts = path.split(/[\\/]/); // Split by both forward and back slashes
    return parts[parts.length - 1] || path; // Fallback to full path if splitting fails
  };

  return (
    <div className="bg-gray-100 border-b border-gray-300">
      {/* Main ribbon */}
      <div className="flex items-center px-4 py-2 gap-6">
        {/* File menu */}
        <div className="relative">
          <button
            className="px-4 py-2 bg-blue-600 hover:bg-blue-700 text-white rounded font-semibold text-sm flex items-center gap-2"
            onClick={() => setShowFileMenu(!showFileMenu)}
            aria-haspopup="menu"
            aria-expanded={showFileMenu}
          >
            File
            <span className="text-xs" aria-hidden="true">
              ▼
            </span>
          </button>

          {showFileMenu && (
            <>
              {/* Backdrop to close menu */}
              <div className="fixed inset-0 z-10" onClick={() => setShowFileMenu(false)} />
              {/* Menu */}
              <div
                role="menu"
                aria-label="File"
                className="absolute top-full left-0 mt-1 bg-white border border-gray-300 rounded shadow-lg z-20 min-w-[200px]"
              >
                <button
                  role="menuitem"
                  className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                  onClick={() => {
                    onNew();
                    setShowFileMenu(false);
                  }}
                >
                  <span className="text-lg">📄</span>
                  New
                  <span className="ml-auto text-xs text-gray-500">Ctrl+N</span>
                </button>
                <button
                  role="menuitem"
                  className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                  onClick={() => {
                    onOpen();
                    setShowFileMenu(false);
                  }}
                >
                  <span className="text-lg">📂</span>
                  Open
                  <span className="ml-auto text-xs text-gray-500">Ctrl+O</span>
                </button>
                <div className="border-t border-gray-200" />
                <button
                  role="menuitem"
                  className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                  onClick={() => {
                    onSave();
                    setShowFileMenu(false);
                  }}
                >
                  <span className="text-lg">💾</span>
                  Save
                  <span className="ml-auto text-xs text-gray-500">Ctrl+S</span>
                  {isDirty && <span className="ml-1 text-orange-500">●</span>}
                </button>
                <button
                  role="menuitem"
                  className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                  onClick={() => {
                    onSaveAs();
                    setShowFileMenu(false);
                  }}
                >
                  <span className="text-lg">💾</span>
                  Save As...
                  <span className="ml-auto text-xs text-gray-500">Ctrl+Shift+S</span>
                </button>
                <div className="border-t border-gray-200" />
                {onExportExcel && (
                  <button
                    role="menuitem"
                    className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                    onClick={() => {
                      onExportExcel();
                      setShowFileMenu(false);
                    }}
                  >
                    <span className="text-lg">📊</span>
                    Export to Excel...
                  </button>
                )}
                {onOpenExampleDialog && (
                  <button
                    role="menuitem"
                    className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                    onClick={() => {
                      onOpenExampleDialog();
                      setShowFileMenu(false);
                    }}
                  >
                    <span className="text-lg">📚</span>
                    Open Example...
                  </button>
                )}
                {/* Recent Files section */}
                {onOpenRecent && (
                  <>
                    <div className="border-t border-gray-200" />
                    <div className="px-4 py-1 text-xs text-gray-500 font-semibold">
                      Recent Files
                    </div>
                    {recentFiles.length > 0 ? (
                      recentFiles.map((path) => (
                        <button
                          key={path}
                          role="menuitem"
                          className="w-full px-4 py-2 text-left hover:bg-gray-100 text-sm flex items-center gap-2"
                          onClick={() => {
                            onOpenRecent(path);
                            setShowFileMenu(false);
                          }}
                          title={path}
                        >
                          <span className="text-lg">🕒</span>
                          <span className="truncate">{getFilename(path)}</span>
                        </button>
                      ))
                    ) : (
                      <div className="px-4 py-2 text-sm text-gray-400 italic">No recent files</div>
                    )}
                  </>
                )}
              </div>
            </>
          )}
        </div>

        {/* Divider */}
        <div className="h-8 w-px bg-gray-300" />

        {/* Display mode toggle */}
        <div className="flex items-center gap-2">
          <span className="text-sm font-semibold text-gray-700">Display:</span>
          <div className="flex bg-white border border-gray-300 rounded overflow-hidden">
            {displayModeOptions.map((option) => (
              <button
                key={option.value}
                className={`
                  px-3 py-1 text-sm flex items-center gap-1 border-r border-gray-300 last:border-r-0
                  ${
                    displayMode === option.value
                      ? 'bg-blue-500 text-white'
                      : 'hover:bg-gray-100 text-gray-700'
                  }
                `}
                onClick={() => onDisplayModeChange(option.value)}
                title={option.label}
                aria-label={option.label}
                aria-pressed={displayMode === option.value}
              >
                <span aria-hidden="true">{option.icon}</span>
                <span className="hidden sm:inline">{option.label}</span>
              </button>
            ))}
          </div>
        </div>

        {/* Divider */}
        <div className="h-8 w-px bg-gray-300" />

        {/* Quick actions */}
        <div className="flex items-center gap-2">
          <button
            className={historyButtonClass(canUndo)}
            title={canUndo ? `Undo ${historyState?.undo_label ?? ''}`.trim() : 'Nothing to undo'}
            onClick={onUndo}
            disabled={!canUndo}
            aria-disabled={!canUndo}
            aria-keyshortcuts="Control+Z Meta+Z"
          >
            ↶ Undo
          </button>
          <button
            className={historyButtonClass(canRedo)}
            title={canRedo ? `Redo ${historyState?.redo_label ?? ''}`.trim() : 'Nothing to redo'}
            onClick={onRedo}
            disabled={!canRedo}
            aria-disabled={!canRedo}
            aria-keyshortcuts="Control+Y Meta+Y Control+Shift+Z Meta+Shift+Z"
          >
            ↷ Redo
          </button>
        </div>

        {/* Divider */}
        <div className="h-8 w-px bg-gray-300" />

        {/* Settings */}
        <button
          className="px-3 py-1 bg-white border border-gray-300 hover:bg-gray-50 rounded text-sm flex items-center gap-2"
          onClick={onOpenPreferences}
          title="Unit Preferences"
          aria-label="Unit Preferences"
        >
          ⚙️ <span className="hidden md:inline">Unit Settings</span>
        </button>

        {/* Named Ranges */}
        {onOpenNamedRanges && (
          <>
            <div className="h-8 w-px bg-gray-300" />
            <button
              className="px-3 py-1 bg-white border border-gray-300 hover:bg-gray-50 rounded text-sm flex items-center gap-2"
              onClick={onOpenNamedRanges}
              title="Manage Named Ranges"
              aria-label="Manage Named Ranges"
            >
              🏷️ <span className="hidden md:inline">Named Ranges</span>
            </button>
          </>
        )}

        {/* Debug Export */}
        {onDebugExport && (
          <>
            <div className="h-8 w-px bg-gray-300" />
            <button
              className="px-3 py-1 bg-white border border-gray-300 hover:bg-gray-50 rounded text-sm flex items-center gap-2"
              onClick={onDebugExport}
              title="Copy debug info to clipboard"
              aria-label="Copy debug info to clipboard"
            >
              📋 <span className="hidden md:inline">Debug Export</span>
            </button>
          </>
        )}
      </div>

      {/* Secondary toolbar (optional) */}
      <div className="bg-gray-50 px-4 py-1 flex items-center gap-4 text-xs text-gray-600">
        <span>Ready</span>
        {isDirty && (
          <span className="flex items-center gap-1 text-orange-600">
            <span>●</span>
            <span>Unsaved changes</span>
          </span>
        )}
      </div>
    </div>
  );
}
