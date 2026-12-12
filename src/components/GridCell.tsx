import type { RefObject } from 'react';
import type { Cell } from '../types/workbook';

export interface GridCellProps {
  col: string;
  row: number;
  /** The column's position among the data columns (0 for A). */
  colIndex: number;
  cell: Cell | undefined;
  width: number;
  height: number;
  isSelected: boolean;
  /** Whether this cell is being edited. */
  isEditing: boolean;
  /** Whether any cell is being edited. */
  isAnyCellEditing: boolean;
  /** Whether the formula picker points at this cell. */
  isPicker: boolean;
  /** Whether this cell is the grid's one Tab stop. */
  isTabStop: boolean;
  /** The id of the element describing this cell's error or warning. */
  descriptionId: string | undefined;
  /** The editor's text, while this cell is being edited. */
  editValue: string;
  editorRef: RefObject<HTMLInputElement>;
  onFocus: () => void;
  onClick: () => void;
  onDoubleClick: () => void;
  onEditorChange: (value: string) => void;
  onEditorKeyDown: (e: React.KeyboardEvent) => void;
}

/**
 * One data cell of the grid: its display text with the formula and warning
 * markers, or the in-cell editor while it is being edited. Owns no state;
 * `Grid` decides what it shows and handles what happens in it.
 */
export default function GridCell({
  col,
  row,
  colIndex,
  cell,
  width,
  height,
  isSelected,
  isEditing,
  isAnyCellEditing,
  isPicker,
  isTabStop,
  descriptionId,
  editValue,
  editorRef,
  onFocus,
  onClick,
  onDoubleClick,
  onEditorChange,
  onEditorKeyDown,
}: GridCellProps) {
  const address = `${col}${row}`;
  const hasWarning = Boolean(cell?.warning && cell.warning.length > 0);
  const hasFormula = Boolean(cell?.formula && cell.formula.length > 0);
  const isNumeric = cell?.value.type === 'number';

  // Highlight logic:
  // 1. Picker cell gets green highlight when active (isPicker)
  // 2. Editing cell gets blue highlight when being edited (isEditing)
  // 3. Selected cell gets blue highlight when not editing (isSelected && no cell is being edited)
  const shouldHighlight = isPicker || isEditing || (isSelected && !isAnyCellEditing);

  return (
    <td
      data-cell={address}
      role="gridcell"
      aria-rowindex={row + 1}
      aria-colindex={colIndex + 2}
      aria-selected={isSelected}
      aria-invalid={descriptionId ? true : undefined}
      aria-describedby={descriptionId}
      tabIndex={isTabStop && !isEditing ? 0 : -1}
      onFocus={onFocus}
      style={{
        width: `${width}px`,
        minWidth: `${width}px`,
        maxWidth: `${width}px`,
        height: `${height}px`,
      }}
      className={`
                      border border-gray-300 px-0 text-sm relative
                      ${!isEditing && 'cursor-pointer hover:bg-blue-50 transition-colors'}
                      ${shouldHighlight ? 'bg-blue-100 ring-2 ring-blue-500 ring-inset' : ''}
                      ${isPicker ? 'bg-green-200 ring-2 ring-green-500 ring-inset' : ''}
                      ${hasWarning ? 'bg-orange-50 border-orange-300' : ''}
                      ${hasFormula && !hasWarning && !shouldHighlight ? 'bg-blue-50/60' : ''}
                    `}
      onClick={() => !isEditing && onClick()}
      onDoubleClick={() => !isEditing && onDoubleClick()}
      title={cell?.warning || cell?.formula || undefined}
    >
      {isEditing ? (
        <input
          ref={editorRef}
          aria-label={`Edit cell ${address}`}
          type="text"
          className="w-full h-full px-2 border-none focus:outline-none bg-white"
          value={editValue}
          onChange={(e) => onEditorChange(e.target.value)}
          onKeyDown={onEditorKeyDown}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          spellCheck={false}
        />
      ) : (
        <div className={`px-2 flex items-center h-full ${isNumeric ? 'justify-end' : ''}`}>
          {hasFormula && !hasWarning && (
            <span
              aria-hidden="true"
              className="text-blue-500 text-[11px] mr-1 opacity-55"
              title={cell?.formula || ''}
            >
              ƒ
            </span>
          )}
          <span className={`flex-1 ${isNumeric ? 'text-right' : ''}`}>
            {cell?.displayText ?? ''}
          </span>
          {hasWarning && (
            <span
              aria-hidden="true"
              className="text-orange-500 text-xs ml-1"
              title={cell?.warning || ''}
            >
              ⚠️
            </span>
          )}
        </div>
      )}
    </td>
  );
}
