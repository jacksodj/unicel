import type { Sheets } from '../hooks/useSheets';

export interface SheetTabsProps {
  /** The sheets, the one shown, the rename in progress and the sheet commands. */
  sheets: Pick<
    Sheets,
    | 'sheetNames'
    | 'activeSheetIndex'
    | 'renamingIndex'
    | 'renameValue'
    | 'setRenameValue'
    | 'change'
    | 'add'
    | 'remove'
    | 'startRename'
    | 'commitRename'
    | 'cancelRename'
  >;
}

/**
 * The row of sheet tabs under the formula bar: click to show a sheet,
 * double-click to rename it, × to delete it (not offered for the only
 * sheet), + to add one. Owns no state.
 */
export default function SheetTabs({ sheets }: SheetTabsProps) {
  const { sheetNames, activeSheetIndex, renamingIndex, renameValue } = sheets;
  return (
    <div className="border-b border-gray-300 bg-gray-50 px-2 py-1 flex gap-1 items-center">
      {sheetNames.map((name, index) => (
        <div key={index} className="relative">
          {renamingIndex === index ? (
            <input
              type="text"
              className="px-3 py-1 border border-blue-500 rounded-t text-sm font-semibold focus:outline-none"
              value={renameValue}
              onChange={(e) => sheets.setRenameValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  sheets.commitRename();
                } else if (e.key === 'Escape') {
                  sheets.cancelRename();
                }
              }}
              onBlur={sheets.cancelRename}
              autoFocus
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="off"
              spellCheck={false}
            />
          ) : (
            <button
              className={`px-3 py-1 border border-gray-300 rounded-t text-sm font-semibold transition-colors flex items-center gap-2 ${
                index === activeSheetIndex
                  ? 'bg-white border-b-transparent'
                  : 'bg-gray-200 hover:bg-gray-100'
              }`}
              onClick={() => sheets.change(index)}
              onDoubleClick={() => sheets.startRename(index, name)}
            >
              <span>{name}</span>
              {sheetNames.length > 1 && (
                <span
                  className="text-gray-500 hover:text-red-600 transition-colors"
                  onClick={(e) => {
                    e.stopPropagation();
                    sheets.remove(index, name);
                  }}
                  title="Delete sheet"
                  aria-label={`Delete sheet ${name}`}
                >
                  ×
                </span>
              )}
            </button>
          )}
        </div>
      ))}
      <button
        className="px-3 py-1 text-gray-600 hover:text-gray-800 hover:bg-gray-100 rounded text-sm font-bold transition-colors"
        onClick={sheets.add}
        title="Add new sheet"
        aria-label="Add new sheet"
      >
        +
      </button>
    </div>
  );
}
