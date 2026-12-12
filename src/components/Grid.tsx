import { useState, useRef, useId } from 'react';
import type { Cell, CellAddress } from '../types/workbook';
import { getCellAddress, colNumberToLetter } from '../lib/address';
import { ColumnContextMenu, RowContextMenu, ContextMenuPosition } from './GridContextMenu';
import GridCell from './GridCell';
import { useGridSizing } from '../hooks/useGridSizing';
import { useGridSelection } from '../hooks/useGridSelection';
import { useCellEditor } from '../hooks/useCellEditor';
import { useGridKeyboard } from '../hooks/useGridKeyboard';

interface GridProps {
  cells: Map<string, Cell>;
  rowCount?: number;
  colCount?: number;
  onCellSelect?: (address: CellAddress) => void;
  onCellEdit?: (address: CellAddress, value: string) => void;
  /** Leave edit mode without changing the cell. */
  onCancelEdit?: (address: CellAddress) => void;
  onCellDoubleClick?: (address: CellAddress) => void;
  selectedCell?: CellAddress | null;
  editingCell?: CellAddress | null;
  editValue?: string;
  /**
   * The text the current edit started with, captured when the edit started.
   * The edit counts as modified while `editValue` differs from it.
   */
  editStartValue?: string;
  onEditValueChange?: (value: string) => void;
  /** The sheet shown; sizes are read from and saved to it. */
  activeSheetIndex?: number;
  onInsertColumnBefore?: (col: string) => void;
  onInsertColumnAfter?: (col: string) => void;
  onInsertRowBefore?: (row: number) => void;
  onInsertRowAfter?: (row: number) => void;
  onDeleteColumn?: (col: string) => void;
  onDeleteRow?: (row: number) => void;
  /** Called after a column width or row height has been saved to the backend. */
  onLayoutChange?: () => void;
  /** Changes when column widths or row heights may have changed in the backend (undo, redo). */
  layoutVersion?: number;
}

/**
 * The spreadsheet grid: headers, cells, the in-cell editor and the header
 * context menus. It shows what its owner gives it (cells, selection, edit
 * text) and reports what the user does; it owns only presentation state
 * (hover, open menus) and delegates to hooks for sizes (`useGridSizing`),
 * the shown selection and focus (`useGridSelection`), the editor's keys and
 * formula picker (`useCellEditor`) and navigation keys (`useGridKeyboard`).
 */
export default function Grid({
  cells,
  rowCount = 50,
  colCount = 26,
  onCellSelect,
  onCellEdit,
  onCancelEdit,
  onCellDoubleClick,
  selectedCell,
  editingCell,
  editValue = '',
  editStartValue = '',
  onEditValueChange,
  activeSheetIndex = 0,
  onInsertColumnBefore,
  onInsertColumnAfter,
  onInsertRowBefore,
  onInsertRowAfter,
  onDeleteColumn,
  onDeleteRow,
  onLayoutChange,
  layoutVersion = 0,
}: GridProps) {
  const [hoveredColumn, setHoveredColumn] = useState<string | null>(null);
  const [hoveredRow, setHoveredRow] = useState<number | null>(null);
  const [columnContextMenu, setColumnContextMenu] = useState<{
    column: string;
    position: ContextMenuPosition;
  } | null>(null);
  const [rowContextMenu, setRowContextMenu] = useState<{
    row: number;
    position: ContextMenuPosition;
  } | null>(null);
  const gridContainerRef = useRef<HTMLDivElement>(null);
  const descriptionIdPrefix = useId();

  const { localSelectedCell, setLocalSelectedCell, selectedCellRef } = useGridSelection(
    selectedCell,
    editingCell,
    gridContainerRef
  );
  const { columnWidth, rowHeight, startColumnResize, startRowResize } = useGridSizing({
    activeSheetIndex,
    cellCount: cells.size,
    layoutVersion,
    onLayoutChange,
  });
  const editor = useCellEditor({
    editingCell,
    editValue,
    editStartValue,
    activeSheetIndex,
    rowCount,
    colCount,
    setLocalSelectedCell,
    onCellSelect,
    onCellEdit,
    onCancelEdit,
    onCellDoubleClick,
    onEditValueChange,
  });
  useGridKeyboard({
    selectedCellRef,
    editingCell,
    editorRef: editor.inputRef,
    rowCount,
    colCount,
    setLocalSelectedCell,
    onCellSelect,
    onCellDoubleClick,
    onEditValueChange,
  });

  // Generate column headers (A, B, C, ...)
  const columns = Array.from({ length: colCount }, (_, i) => colNumberToLetter(i + 1));

  // Generate row numbers (1, 2, 3, ...)
  const rows = Array.from({ length: rowCount }, (_, i) => i + 1);

  const handleCellClick = (col: string, row: number) => {
    // In formula mode with cell picker active, clicking should pick the cell
    if (editor.isPicking) {
      editor.insertCellReference(col, row);
      return;
    }

    const address = { col, row };

    // First, update the selected cell (this updates formula bar, unit indicator, etc.)
    if (onCellSelect) {
      onCellSelect(address);
    }

    // Then start editing immediately
    if (onCellDoubleClick) {
      onCellDoubleClick(address);
    }
  };

  // Context menu handlers
  const handleColumnContextMenu = (col: string, event: React.MouseEvent) => {
    event.preventDefault();
    setColumnContextMenu({
      column: col,
      position: { x: event.clientX, y: event.clientY },
    });
  };

  const handleRowContextMenu = (row: number, event: React.MouseEvent) => {
    event.preventDefault();
    setRowContextMenu({
      row,
      position: { x: event.clientX, y: event.clientY },
    });
  };

  // The cell that takes part in the Tab order (roving tabIndex): the
  // selected cell, or A1 when nothing is selected.
  const tabStop = localSelectedCell ?? { col: 'A', row: 1 };

  // Accessible descriptions for cells with an error or a unit warning. They
  // live outside the table so they do not become part of a cell's name.
  const cellDescriptions: Array<{ id: string; text: string }> = [];
  const describe = (address: string, cell: Cell | undefined): string | undefined => {
    if (!cell) return undefined;
    const parts: string[] = [];
    if (cell.value.type === 'error') parts.push(`Error: ${cell.value.message}`);
    if (cell.warning) parts.push(`Warning: ${cell.warning}`);
    if (parts.length === 0) return undefined;
    const id = `${descriptionIdPrefix}-desc-${address}`;
    cellDescriptions.push({ id, text: parts.join('. ') });
    return id;
  };

  return (
    <div ref={gridContainerRef} className="overflow-auto h-full w-full border border-gray-300">
      <table
        className="border-collapse"
        role="grid"
        aria-label="Spreadsheet"
        aria-rowcount={rowCount + 1}
        aria-colcount={colCount + 1}
      >
        <thead className="sticky top-0 bg-gray-100 z-10" role="rowgroup">
          <tr role="row" aria-rowindex={1}>
            {/* Corner cell */}
            <th
              role="columnheader"
              aria-colindex={1}
              className="border border-gray-300 bg-gray-200 w-12 h-8 text-xs font-semibold text-gray-600"
            ></th>
            {/* Column headers */}
            {columns.map((col, colIndex) => {
              const width = columnWidth(col);
              return (
                <th
                  key={col}
                  role="columnheader"
                  aria-colindex={colIndex + 2}
                  style={{ width: `${width}px`, minWidth: `${width}px`, maxWidth: `${width}px` }}
                  className={`relative border border-gray-300 h-8 text-xs font-semibold text-gray-700 cursor-pointer transition-colors ${
                    hoveredColumn === col ? 'bg-blue-200' : 'bg-gray-100 hover:bg-blue-100'
                  }`}
                  onMouseEnter={() => setHoveredColumn(col)}
                  onMouseLeave={() => setHoveredColumn(null)}
                  onContextMenu={(e) => handleColumnContextMenu(col, e)}
                >
                  {col}
                  {/* Column resize handle */}
                  <div
                    aria-hidden="true"
                    className="absolute right-0 top-0 bottom-0 w-1 cursor-col-resize hover:bg-blue-500 hover:w-1.5 transition-all"
                    onMouseDown={(e) => startColumnResize(col, e)}
                    onClick={(e) => e.stopPropagation()}
                  />
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody role="rowgroup">
          {rows.map((row) => {
            const height = rowHeight(row);
            return (
              <tr key={row} role="row" aria-rowindex={row + 1} style={{ height: `${height}px` }}>
                {/* Row header */}
                <td
                  role="rowheader"
                  aria-colindex={1}
                  className={`relative border border-gray-300 w-12 text-xs font-semibold text-gray-700 text-center sticky left-0 cursor-pointer transition-colors ${
                    hoveredRow === row ? 'bg-blue-200' : 'bg-gray-100 hover:bg-blue-100'
                  }`}
                  style={{ height: `${height}px` }}
                  onMouseEnter={() => setHoveredRow(row)}
                  onMouseLeave={() => setHoveredRow(null)}
                  onContextMenu={(e) => handleRowContextMenu(row, e)}
                >
                  {row}
                  {/* Row resize handle */}
                  <div
                    aria-hidden="true"
                    className="absolute bottom-0 left-0 right-0 h-1 cursor-row-resize hover:bg-blue-500 hover:h-1.5 transition-all"
                    onMouseDown={(e) => startRowResize(row, e)}
                    onClick={(e) => e.stopPropagation()}
                  />
                </td>
                {/* Cells */}
                {columns.map((col, colIndex) => {
                  const address = getCellAddress(col, row);
                  const cell = cells.get(address);
                  const isSelected =
                    localSelectedCell?.col === col && localSelectedCell?.row === row;
                  const isEditing = editingCell?.col === col && editingCell?.row === row;
                  return (
                    <GridCell
                      key={address}
                      col={col}
                      row={row}
                      colIndex={colIndex}
                      cell={cell}
                      width={columnWidth(col)}
                      height={height}
                      isSelected={isSelected}
                      isEditing={isEditing}
                      isAnyCellEditing={Boolean(editingCell)}
                      isPicker={editor.pickerCell?.col === col && editor.pickerCell?.row === row}
                      isTabStop={tabStop.col === col && tabStop.row === row}
                      descriptionId={describe(address, cell)}
                      editValue={editValue}
                      editorRef={editor.inputRef}
                      onFocus={() => {
                        // Tabbing into the grid with nothing selected selects the cell it lands on.
                        if (!localSelectedCell && !editingCell && onCellSelect) {
                          setLocalSelectedCell({ col, row });
                          onCellSelect({ col, row });
                        }
                      }}
                      onClick={() => handleCellClick(col, row)}
                      onDoubleClick={() => onCellDoubleClick?.({ col, row })}
                      onEditorChange={editor.handleInputChange}
                      onEditorKeyDown={(e) => editor.handleKeyDown(e, col, row)}
                    />
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      </table>

      <div hidden>
        {cellDescriptions.map(({ id, text }) => (
          <span key={id} id={id}>
            {text}
          </span>
        ))}
      </div>

      {/* Context menus */}
      {columnContextMenu && onInsertColumnBefore && onInsertColumnAfter && onDeleteColumn && (
        <ColumnContextMenu
          position={columnContextMenu.position}
          column={columnContextMenu.column}
          onClose={() => setColumnContextMenu(null)}
          onInsertBefore={onInsertColumnBefore}
          onInsertAfter={onInsertColumnAfter}
          onDelete={onDeleteColumn}
        />
      )}

      {rowContextMenu && onInsertRowBefore && onInsertRowAfter && onDeleteRow && (
        <RowContextMenu
          position={rowContextMenu.position}
          row={rowContextMenu.row}
          onClose={() => setRowContextMenu(null)}
          onInsertBefore={onInsertRowBefore}
          onInsertAfter={onInsertRowAfter}
          onDelete={onDeleteRow}
        />
      )}
    </div>
  );
}
