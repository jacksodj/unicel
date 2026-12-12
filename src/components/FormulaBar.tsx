import type { CellAddress } from '../types/workbook';
import { getCellAddress } from '../lib/address';
import type { CellName } from '../hooks/useCellName';

export interface FormulaBarProps {
  /** The selected cell; with none the bar is disabled and the name box hidden. */
  selectedCell: CellAddress | null;
  /** The name box: the selected cell's name and its edit. */
  cellName: Pick<
    CellName,
    'name' | 'isEditing' | 'editValue' | 'setEditValue' | 'startEditing' | 'cancel'
  >;
  /** Save the name box (Enter or leaving it). */
  onSaveName: () => void;
  /** The edit text, shared with the in-cell editor. */
  value: string;
  onChange: (value: string) => void;
  /** Enter: commit the text to the selected cell. */
  onCommit: () => void;
}

/**
 * The bar above the grid: the name box (the selected cell's name or
 * address, which a click turns into an editor) and the text of the
 * selected cell. Owns no state.
 */
export default function FormulaBar({
  selectedCell,
  cellName,
  onSaveName,
  value,
  onChange,
  onCommit,
}: FormulaBarProps) {
  return (
    <div className="border-b border-gray-300 p-2 bg-gray-50">
      <div className="flex items-center gap-2">
        {selectedCell &&
          (cellName.isEditing ? (
            <input
              type="text"
              className="px-2 py-1 border border-blue-500 rounded text-sm focus:outline-none min-w-[80px]"
              value={cellName.editValue}
              onChange={(e) => cellName.setEditValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  onSaveName();
                } else if (e.key === 'Escape') {
                  cellName.cancel();
                }
              }}
              onBlur={onSaveName}
              placeholder={getCellAddress(selectedCell.col, selectedCell.row)}
              autoFocus
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="off"
              spellCheck={false}
            />
          ) : (
            <span
              className="text-sm font-semibold text-gray-700 cursor-pointer hover:bg-gray-200 px-2 py-1 rounded transition-colors min-w-[60px]"
              onClick={cellName.startEditing}
              title="Click to edit named range"
            >
              {cellName.name || getCellAddress(selectedCell.col, selectedCell.row)}
            </span>
          ))}
        <input
          type="text"
          className="flex-1 px-2 py-1 border border-gray-300 rounded text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              onCommit();
            }
          }}
          placeholder="Select a cell to edit..."
          disabled={!selectedCell}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
        />
      </div>
    </div>
  );
}
