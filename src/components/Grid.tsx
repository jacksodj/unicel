import { useState, useRef, useEffect, useId } from 'react';
import type { Cell, CellAddress } from '../types/workbook';
import { getCellAddress, colNumberToLetter, colLetterToNumber } from '../lib/address';
import { isKeyForAnotherControl } from '../lib/keyboard';
import { tauriApi } from '../api/tauri';
import { errorMessage } from '../api/errors';
import { ColumnContextMenu, RowContextMenu, ContextMenuPosition } from './GridContextMenu';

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

interface ResizeState {
  type: 'column' | 'row';
  target: string | number;
  startPos: number;
  startSize: number;
}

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
  const [isFormulaMode, setIsFormulaMode] = useState(false);
  const [pickerCell, setPickerCell] = useState<CellAddress | null>(null);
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
  const [columnWidths, setColumnWidths] = useState<Record<string, number>>({});
  const [rowHeights, setRowHeights] = useState<Record<number, number>>({});
  const [resizeState, setResizeState] = useState<ResizeState | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const gridContainerRef = useRef<HTMLDivElement>(null);
  const descriptionIdPrefix = useId();

  // Use local state that syncs with prop to ensure immediate visual updates
  const [localSelectedCell, setLocalSelectedCell] = useState<CellAddress | null>(
    selectedCell || null
  );
  const selectedCellRef = useRef<CellAddress | null | undefined>(selectedCell);

  // Keep ref and local state in sync with prop
  useEffect(() => {
    selectedCellRef.current = selectedCell;
    setLocalSelectedCell(selectedCell || null);
  }, [selectedCell]);

  // Load stored column widths and row heights
  useEffect(() => {
    // Only load dimensions after cells are loaded (indicates sheet is ready),
    // or when told they changed
    if (cells.size === 0 && layoutVersion === 0) return;

    const loadDimensions = async () => {
      try {
        const widths = await tauriApi.getAllColumnWidths(activeSheetIndex);
        const heights = await tauriApi.getAllRowHeights(activeSheetIndex);
        setColumnWidths(widths);
        setRowHeights(heights);
      } catch (error) {
        console.error('Error loading dimensions:', errorMessage(error));
      }
    };
    loadDimensions();
  }, [activeSheetIndex, cells.size, layoutVersion]);

  // Focus and select input when editing starts (but not on every value change)
  useEffect(() => {
    if (editingCell) {
      // Focus after a brief delay to ensure input is rendered
      setTimeout(() => {
        if (inputRef.current) {
          inputRef.current.focus();
          inputRef.current.select();
        }
      }, 0);
    }
  }, [editingCell]);

  // Whether the edit changed the text it started with. Derived on every
  // render, so it never lags behind the editor's value.
  const isModified = editingCell != null && editValue !== editStartValue;

  // Update formula mode when edit value changes
  useEffect(() => {
    setIsFormulaMode(editValue.startsWith('='));
    if (!editValue.startsWith('=')) {
      setPickerCell(null);
    }
  }, [editValue]);

  // Auto-scroll to keep selected cell visible
  useEffect(() => {
    if (!selectedCell || !gridContainerRef.current) return;

    // Find the selected cell element using data attribute
    const cellElement = gridContainerRef.current.querySelector(
      `[data-cell="${selectedCell.col}${selectedCell.row}"]`
    );

    if (cellElement) {
      cellElement.scrollIntoView({
        behavior: 'smooth',
        block: 'nearest', // Only scroll vertically if needed
        inline: 'nearest', // Only scroll horizontally if needed
      });
    }
  }, [selectedCell]);

  // Roving focus: while keyboard focus is in the grid (or was lost when the
  // cell editor closed), keep it on the selected cell so the grid stays
  // reachable with Tab and screen readers follow the selection.
  useEffect(() => {
    const container = gridContainerRef.current;
    if (!container || editingCell || !localSelectedCell) return;
    const active = document.activeElement;
    const focusInGrid = active !== null && container.contains(active);
    const focusLost = active === null || active === document.body;
    if (!focusInGrid && !focusLost) return;
    const cellElement = container.querySelector<HTMLElement>(
      `[data-cell="${localSelectedCell.col}${localSelectedCell.row}"]`
    );
    if (cellElement && cellElement !== active) {
      cellElement.focus({ preventScroll: true });
    }
  }, [localSelectedCell, editingCell]);

  // Handle arrow key navigation in normal mode (not editing)
  useEffect(() => {
    const handleGlobalKeyDown = (e: KeyboardEvent) => {
      // Only handle navigation when not editing and a cell is selected
      // Use ref to get the current value without stale closure issues
      const currentSelectedCell = selectedCellRef.current;
      if (editingCell || !currentSelectedCell || !onCellSelect) return;
      // Keys typed into the formula bar, a dialog or a menu are not the grid's.
      if (isKeyForAnotherControl(e, inputRef.current)) return;

      const currentColNum = colLetterToNumber(currentSelectedCell.col);
      let newCol: string | null = null;
      let newRow: number | null = null;

      switch (e.key) {
        case 'ArrowUp':
          e.preventDefault();
          newCol = currentSelectedCell.col;
          newRow = Math.max(1, currentSelectedCell.row - 1);
          break;
        case 'ArrowDown':
          e.preventDefault();
          newCol = currentSelectedCell.col;
          newRow = Math.min(rowCount, currentSelectedCell.row + 1);
          break;
        case 'ArrowLeft':
          e.preventDefault();
          newCol = colNumberToLetter(Math.max(1, currentColNum - 1));
          newRow = currentSelectedCell.row;
          break;
        case 'ArrowRight':
          e.preventDefault();
          newCol = colNumberToLetter(Math.min(colCount, currentColNum + 1));
          newRow = currentSelectedCell.row;
          break;
        case 'Enter':
        case 'F2':
          // Start editing on Enter or F2 (with existing content)
          if (onCellDoubleClick) {
            e.preventDefault();
            onCellDoubleClick(currentSelectedCell);
          }
          return;
        default:
          // For regular printable characters, start editing with that character
          // Ignore special keys and modifier combinations
          if (
            e.key.length === 1 &&
            !e.ctrlKey &&
            !e.metaKey &&
            !e.altKey &&
            onCellDoubleClick &&
            onEditValueChange
          ) {
            e.preventDefault();
            // Start editing and set the typed character as initial value
            onCellDoubleClick(currentSelectedCell);
            // Set the value in the next tick after edit mode is activated
            setTimeout(() => onEditValueChange(e.key), 0);
          }
          return;
      }

      // Only call onCellSelect if we have a new position
      if (newCol !== null && newRow !== null) {
        const newAddress = { col: newCol, row: newRow };
        // Optimistically update local state immediately for instant visual feedback
        setLocalSelectedCell(newAddress);
        // Then call parent callback
        onCellSelect(newAddress);
      }
    };

    // Attach to document so we catch all keyboard events
    document.addEventListener('keydown', handleGlobalKeyDown);
    return () => document.removeEventListener('keydown', handleGlobalKeyDown);
  }, [editingCell, onCellSelect, onCellDoubleClick, onEditValueChange, rowCount, colCount]);
  // Generate column headers (A, B, C, ...)
  const columns = Array.from({ length: colCount }, (_, i) => colNumberToLetter(i + 1));

  // Generate row numbers (1, 2, 3, ...)
  const rows = Array.from({ length: rowCount }, (_, i) => i + 1);

  const handleCellClick = (col: string, row: number) => {
    // In formula mode with cell picker active, clicking should pick the cell
    if (isFormulaMode && editingCell && pickerCell) {
      insertCellReference(col, row);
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

  const isCellSelected = (col: string, row: number): boolean => {
    // Use local state for immediate visual feedback
    return localSelectedCell?.col === col && localSelectedCell?.row === row;
  };

  const isCellEditing = (col: string, row: number): boolean => {
    return editingCell?.col === col && editingCell?.row === row;
  };

  const insertCellReference = async (col: string, row: number) => {
    const cellRef = getCellAddress(col, row);

    // Check if this cell has a named range
    try {
      const namedRange = await tauriApi.getNamedRangeForCell(activeSheetIndex, cellRef);
      const referenceToInsert = namedRange || cellRef;

      if (onEditValueChange) {
        onEditValueChange(editValue + referenceToInsert);
      }
    } catch (error) {
      // If there's an error, fall back to using the cell address
      console.error('Error checking for named range:', errorMessage(error));
      if (onEditValueChange) {
        onEditValueChange(editValue + cellRef);
      }
    }

    setPickerCell(null);
    // Return focus to input
    setTimeout(() => inputRef.current?.focus(), 0);
  };

  const movePicker = (deltaCol: number, deltaRow: number) => {
    if (!editingCell) return;

    const currentCol = pickerCell?.col || editingCell.col;
    const currentRow = pickerCell?.row || editingCell.row;

    const currentColNum = colLetterToNumber(currentCol);
    const newColNum = Math.max(1, Math.min(colCount, currentColNum + deltaCol));
    const newRow = Math.max(1, Math.min(rowCount, currentRow + deltaRow));

    setPickerCell({
      col: colNumberToLetter(newColNum),
      row: newRow,
    });
  };

  const handleKeyDown = (e: React.KeyboardEvent, col: string, row: number) => {
    // Handle Tab and Shift+Tab for horizontal navigation
    if (e.key === 'Tab') {
      e.preventDefault();

      if (onCellSelect && onCellEdit && onCellDoubleClick) {
        const currentColNum = colLetterToNumber(col);
        const newColNum = e.shiftKey
          ? Math.max(1, currentColNum - 1)
          : Math.min(colCount, currentColNum + 1);
        const newCol = colNumberToLetter(newColNum);

        // A changed edit is committed, an untouched one is left alone;
        // either way Tab moves on and starts editing the next cell.
        if (isModified) {
          onCellEdit({ col, row }, editValue);
        } else {
          onCancelEdit?.({ col, row });
        }
        setTimeout(() => onCellDoubleClick({ col: newCol, row }), 50);
      }
      return;
    }

    // Handle arrow keys for unmodified cells or formula mode
    if (
      e.key === 'ArrowUp' ||
      e.key === 'ArrowDown' ||
      e.key === 'ArrowLeft' ||
      e.key === 'ArrowRight'
    ) {
      // In formula mode, arrow keys activate/move the picker and STAY in edit mode
      if (isFormulaMode) {
        e.preventDefault();

        // Move picker (on first press, movePicker will initialize from editingCell)
        switch (e.key) {
          case 'ArrowUp':
            movePicker(0, -1);
            break;
          case 'ArrowDown':
            movePicker(0, 1);
            break;
          case 'ArrowLeft':
            movePicker(-1, 0);
            break;
          case 'ArrowRight':
            movePicker(1, 0);
            break;
        }
        return; // STAY in edit mode - do NOT exit
      }

      // Non-formula mode: arrow keys save the edit and navigate to new cell
      if (onCellSelect && onCellEdit) {
        e.preventDefault();

        const currentColNum = colLetterToNumber(col);
        let newCol = col;
        let newRow = row;

        switch (e.key) {
          case 'ArrowUp':
            newRow = Math.max(1, row - 1);
            break;
          case 'ArrowDown':
            newRow = Math.min(rowCount, row + 1);
            break;
          case 'ArrowLeft':
            newCol = colNumberToLetter(Math.max(1, currentColNum - 1));
            break;
          case 'ArrowRight':
            newCol = colNumberToLetter(Math.min(colCount, currentColNum + 1));
            break;
        }

        // If cell was modified, save the edit; otherwise cancel without saving
        if (isModified) {
          onCellEdit({ col, row }, editValue);
        } else {
          onCancelEdit?.({ col, row });
        }

        // Move selection to new cell
        const newAddress = { col: newCol, row: newRow };
        // Optimistically update local state immediately for instant visual feedback
        setLocalSelectedCell(newAddress);
        setTimeout(() => onCellSelect(newAddress), 50);
        return;
      }
    }

    // In formula mode with picker active, math operators insert cell reference + operator
    // Only if picker is active (user has pressed arrow keys)
    if (
      isFormulaMode &&
      pickerCell &&
      (e.key === '+' ||
        e.key === '-' ||
        e.key === '*' ||
        e.key === '/' ||
        e.key === '(' ||
        e.key === ')')
    ) {
      e.preventDefault();
      const cellRef = getCellAddress(pickerCell.col, pickerCell.row);

      // Check if this cell has a named range
      tauriApi
        .getNamedRangeForCell(activeSheetIndex, cellRef)
        .then((namedRange) => {
          const referenceToInsert = namedRange || cellRef;
          if (onEditValueChange) {
            onEditValueChange(editValue + referenceToInsert + e.key);
          }
        })
        .catch((error) => {
          // If there's an error, fall back to using the cell address
          console.error('Error checking for named range:', errorMessage(error));
          if (onEditValueChange) {
            onEditValueChange(editValue + cellRef + e.key);
          }
        });

      setPickerCell(null);
      setTimeout(() => inputRef.current?.focus(), 0);
      return;
    }

    if (e.key === 'Enter') {
      // In formula mode with picker active, insert cell reference
      if (isFormulaMode && pickerCell) {
        insertCellReference(pickerCell.col, pickerCell.row);
        e.preventDefault();
        return;
      }

      // Otherwise, save and navigate to next cell
      if (onCellEdit) {
        onCellEdit({ col, row }, editValue);
        // Navigate to next row in same column
        const nextRow = row + 1;
        if (nextRow <= rowCount && onCellDoubleClick) {
          setTimeout(() => onCellDoubleClick({ col, row: nextRow }), 50);
        }
        e.preventDefault();
      }
    } else if (e.key === 'Escape') {
      if (pickerCell) {
        // Cancel picker mode
        setPickerCell(null);
        e.preventDefault();
      } else {
        // Cancel edit: the cell keeps what it held
        onCancelEdit?.({ col, row });
        e.preventDefault();
      }
    }
  };

  const handleInputChange = (value: string) => {
    if (onEditValueChange) {
      onEditValueChange(value);
    }
    // Detect formula mode when user types =
    if (value.startsWith('=') && !isFormulaMode) {
      setIsFormulaMode(true);
    } else if (!value.startsWith('=') && isFormulaMode) {
      setIsFormulaMode(false);
      setPickerCell(null);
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

  // Resize handlers
  const handleColumnResizeStart = (col: string, e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const currentWidth = columnWidths[col] || 100;
    setResizeState({
      type: 'column',
      target: col,
      startPos: e.clientX,
      startSize: currentWidth,
    });
  };

  const handleRowResizeStart = (row: number, e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const currentHeight = rowHeights[row] || 25;
    setResizeState({
      type: 'row',
      target: row,
      startPos: e.clientY,
      startSize: currentHeight,
    });
  };

  // Handle mouse move during resize
  useEffect(() => {
    if (!resizeState) return;

    const handleMouseMove = (e: MouseEvent) => {
      if (resizeState.type === 'column') {
        const delta = e.clientX - resizeState.startPos;
        const newWidth = Math.max(50, resizeState.startSize + delta);
        setColumnWidths((prev) => ({
          ...prev,
          [resizeState.target]: newWidth,
        }));
      } else {
        const delta = e.clientY - resizeState.startPos;
        const newHeight = Math.max(20, resizeState.startSize + delta);
        setRowHeights((prev) => ({
          ...prev,
          [resizeState.target]: newHeight,
        }));
      }
    };

    const handleMouseUp = async () => {
      if (resizeState.type === 'column') {
        const width = columnWidths[resizeState.target as string] || 100;
        try {
          await tauriApi.setColumnWidth(resizeState.target as string, width, activeSheetIndex);
        } catch (error) {
          console.error('Error saving column width:', errorMessage(error));
        }
      } else {
        const height = rowHeights[resizeState.target as number] || 25;
        try {
          await tauriApi.setRowHeight(resizeState.target as number, height, activeSheetIndex);
        } catch (error) {
          console.error('Error saving row height:', errorMessage(error));
        }
      }
      setResizeState(null);
      onLayoutChange?.();
    };

    document.addEventListener('mousemove', handleMouseMove);
    document.addEventListener('mouseup', handleMouseUp);

    return () => {
      document.removeEventListener('mousemove', handleMouseMove);
      document.removeEventListener('mouseup', handleMouseUp);
    };
  }, [resizeState, columnWidths, rowHeights, onLayoutChange, activeSheetIndex]);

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
              const width = columnWidths[col] || 100;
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
                    onMouseDown={(e) => handleColumnResizeStart(col, e)}
                    onClick={(e) => e.stopPropagation()}
                  />
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody role="rowgroup">
          {rows.map((row) => {
            const height = rowHeights[row] || 25;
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
                    onMouseDown={(e) => handleRowResizeStart(row, e)}
                    onClick={(e) => e.stopPropagation()}
                  />
                </td>
                {/* Cells */}
                {columns.map((col, colIndex) => {
                  const address = getCellAddress(col, row);
                  const cell = cells.get(address);
                  const isSelected = isCellSelected(col, row);
                  const isEditing = isCellEditing(col, row);
                  const isPicker = pickerCell?.col === col && pickerCell?.row === row;
                  const hasWarning = Boolean(cell?.warning && cell.warning.length > 0);

                  const hasFormula = Boolean(cell?.formula && cell.formula.length > 0);
                  const isNumeric = cell?.value.type === 'number';

                  // Highlight logic:
                  // 1. Picker cell gets green highlight when active (isPicker)
                  // 2. Editing cell gets blue highlight when being edited (isEditing)
                  // 3. Selected cell gets blue highlight when not editing (isSelected && !editingCell)
                  const shouldHighlight = isPicker || isEditing || (isSelected && !editingCell);

                  const width = columnWidths[col] || 100;
                  const descriptionId = describe(address, cell);
                  const isTabStop = tabStop.col === col && tabStop.row === row;

                  return (
                    <td
                      key={address}
                      data-cell={`${col}${row}`}
                      role="gridcell"
                      aria-rowindex={row + 1}
                      aria-colindex={colIndex + 2}
                      aria-selected={isSelected}
                      aria-invalid={descriptionId ? true : undefined}
                      aria-describedby={descriptionId}
                      tabIndex={isTabStop && !isEditing ? 0 : -1}
                      onFocus={() => {
                        // Tabbing into the grid with nothing selected selects the cell it lands on.
                        if (!localSelectedCell && !editingCell && onCellSelect) {
                          setLocalSelectedCell({ col, row });
                          onCellSelect({ col, row });
                        }
                      }}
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
                      onClick={() => !isEditing && handleCellClick(col, row)}
                      onDoubleClick={() => !isEditing && onCellDoubleClick?.({ col, row })}
                      title={cell?.warning || cell?.formula || undefined}
                    >
                      {isEditing ? (
                        <input
                          ref={inputRef}
                          aria-label={`Edit cell ${address}`}
                          type="text"
                          className="w-full h-full px-2 border-none focus:outline-none bg-white"
                          value={editValue}
                          onChange={(e) => handleInputChange(e.target.value)}
                          onKeyDown={(e) => handleKeyDown(e, col, row)}
                          autoComplete="off"
                          autoCorrect="off"
                          autoCapitalize="off"
                          spellCheck={false}
                        />
                      ) : (
                        <div
                          className={`px-2 flex items-center h-full ${isNumeric ? 'justify-end' : ''}`}
                        >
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
