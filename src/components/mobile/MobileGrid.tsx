/**
 * Touch-enabled grid component for iOS
 *
 * Handles:
 * - Touch gestures (tap, swipe, pinch, long-press)
 * - Drawing only the visible cells
 * - Cell selection and details display
 * - Safe area insets
 *
 * Gestures:
 * - Tap: Select cell
 * - Long-press (context menu): Show cell details popover
 * - Swipe: Scroll grid
 * - Pinch: Zoom in/out
 *
 * Each cell shows the text the backend computed for it (`displayText`).
 */

import { useState, useEffect, useRef, type MouseEvent } from 'react';
import { useGesture } from '@use-gesture/react';
import type { Cell } from '../../types/workbook';
import { colNumberToLetter } from '../../lib/address';
import { haptics } from '../../utils/haptics';
import {
  CELL_HEIGHT,
  CELL_WIDTH,
  ROW_HEADER_WIDTH,
  cellAtPoint,
  visibleRange,
  type Offset,
} from './gridGeometry';

interface MobileGridProps {
  /** The sheet's cells by address. */
  cells: Map<string, Cell>;
  isLoading?: boolean;
  onCellSelect?: (address: string) => void;
  selectedCell?: string | null;
}

interface CellDetailsPopover {
  address: string;
  cell: Cell;
  position: { x: number; y: number };
}

/** Viewport size assumed before the grid has been measured (and in tests). */
const FALLBACK_WIDTH = CELL_WIDTH * 10;
const FALLBACK_HEIGHT = CELL_HEIGHT * 20;

export function MobileGrid({
  cells,
  isLoading = false,
  onCellSelect,
  selectedCell = null,
}: MobileGridProps) {
  const [scrollOffset, setScrollOffset] = useState<Offset>({ x: 0, y: 0 });
  const [zoom, setZoom] = useState(1.0);
  const [cellDetailsPopover, setCellDetailsPopover] = useState<CellDetailsPopover | null>(null);
  const [size, setSize] = useState({ width: FALLBACK_WIDTH, height: FALLBACK_HEIGHT });

  const gridRef = useRef<HTMLDivElement>(null);
  const momentum = useRef<ReturnType<typeof setInterval> | null>(null);

  // Measure the viewport, and again when the window changes size.
  useEffect(() => {
    const measure = () => {
      const el = gridRef.current;
      if (!el) return;
      setSize({
        width: el.clientWidth || FALLBACK_WIDTH,
        height: el.clientHeight || FALLBACK_HEIGHT,
      });
    };
    measure();
    window.addEventListener('resize', measure);
    return () => window.removeEventListener('resize', measure);
  }, [isLoading]);

  // Stop any momentum scrolling when the grid goes away.
  useEffect(
    () => () => {
      if (momentum.current) clearInterval(momentum.current);
    },
    []
  );

  const range = visibleRange(scrollOffset, zoom, size.width, size.height);
  const columns = Array.from({ length: range.colCount }, (_, i) => range.startCol + i);
  const rows = Array.from({ length: range.rowCount }, (_, i) => range.startRow + i);

  /** The cell under a point given in viewport coordinates. */
  const addressAt = (clientX: number, clientY: number): string | null => {
    const rect = gridRef.current?.getBoundingClientRect();
    if (!rect) return null;
    return cellAtPoint(clientX - rect.left, clientY - rect.top, scrollOffset, zoom);
  };

  const handleTap = (event: MouseEvent<HTMLDivElement>) => {
    const address = addressAt(event.clientX, event.clientY);
    if (address) {
      setCellDetailsPopover(null);
      onCellSelect?.(address);
    }
  };

  const handleLongPress = (event: MouseEvent<HTMLDivElement>) => {
    event.preventDefault();
    const address = addressAt(event.clientX, event.clientY);
    const cell = address ? cells.get(address) : undefined;
    if (address && cell) {
      setCellDetailsPopover({ address, cell, position: { x: event.clientX, y: event.clientY } });
      haptics.medium();
    }
  };

  // Gesture handlers
  const bind = useGesture(
    {
      // Drag for scrolling
      onDrag: ({ delta: [dx, dy], velocity: [vx, vy], direction: [dirX, dirY], last }) => {
        setScrollOffset((prev) => ({
          x: Math.min(0, prev.x + dx),
          y: Math.min(0, prev.y + dy),
        }));

        // Apply momentum scrolling on release
        if (last && (Math.abs(vx) > 0.1 || Math.abs(vy) > 0.1)) {
          if (momentum.current) clearInterval(momentum.current);
          const velocity = { x: vx * dirX, y: vy * dirY };
          momentum.current = setInterval(() => {
            velocity.x *= 0.95;
            velocity.y *= 0.95;
            if (Math.abs(velocity.x) < 0.01 && Math.abs(velocity.y) < 0.01) {
              if (momentum.current) clearInterval(momentum.current);
              momentum.current = null;
            } else {
              setScrollOffset((prev) => ({
                x: Math.min(0, prev.x + velocity.x * 10),
                y: Math.min(0, prev.y + velocity.y * 10),
              }));
            }
          }, 16);
        }
      },

      // Pinch for zoom
      onPinch: ({ offset: [scale] }) => {
        setZoom(Math.max(0.5, Math.min(2.0, scale)));
      },
    },
    {
      drag: {
        filterTaps: true,
      },
      pinch: {
        scaleBounds: { min: 0.5, max: 2.0 },
        rubberband: true,
      },
    }
  );

  if (isLoading) {
    return (
      <div className="flex-1 flex items-center justify-center bg-gray-50">
        <div className="text-center">
          <div className="animate-spin rounded-full h-12 w-12 border-b-2 border-blue-500 mx-auto mb-4"></div>
          <p className="text-gray-600">Loading spreadsheet...</p>
        </div>
      </div>
    );
  }

  const scaled = (x: number, y: number) => `translate(${x}px, ${y}px) scale(${zoom})`;

  return (
    <div
      ref={gridRef}
      {...bind()}
      onClick={handleTap}
      onContextMenu={handleLongPress}
      role="grid"
      aria-label="Spreadsheet"
      className="flex-1 overflow-hidden bg-white touch-none relative select-none"
      style={{
        marginLeft: 'env(safe-area-inset-left)',
        marginRight: 'env(safe-area-inset-right)',
      }}
    >
      {/* Cells: panned in both directions */}
      <div
        className="absolute top-0 left-0"
        style={{
          transform: scaled(
            ROW_HEADER_WIDTH * zoom + scrollOffset.x,
            CELL_HEIGHT * zoom + scrollOffset.y
          ),
          transformOrigin: 'top left',
          willChange: 'transform',
        }}
      >
        {rows.map((row) =>
          columns.map((col) => {
            const address = `${colNumberToLetter(col + 1)}${row + 1}`;
            const cell = cells.get(address);
            const isSelected = selectedCell === address;
            return (
              <div
                key={address}
                role="gridcell"
                aria-label={address}
                aria-selected={isSelected}
                className={`absolute border-r border-b border-gray-200 px-2 flex items-center text-sm overflow-hidden whitespace-nowrap ${
                  isSelected
                    ? 'bg-blue-100 border-blue-500'
                    : cell?.warning
                      ? 'bg-orange-50'
                      : 'bg-white'
                } ${cell?.value.type === 'number' ? 'justify-end' : ''} ${
                  cell?.value.type === 'error' ? 'text-red-600' : ''
                }`}
                style={{
                  left: col * CELL_WIDTH,
                  top: row * CELL_HEIGHT,
                  width: CELL_WIDTH,
                  height: CELL_HEIGHT,
                }}
              >
                {cell?.displayText ?? ''}
              </div>
            );
          })
        )}
      </div>

      {/* Column headers: pan sideways only */}
      <div
        className="absolute top-0 left-0 z-10"
        style={{
          transform: scaled(ROW_HEADER_WIDTH * zoom + scrollOffset.x, 0),
          transformOrigin: 'top left',
        }}
      >
        {columns.map((col) => (
          <div
            key={col}
            role="columnheader"
            className="absolute flex items-center justify-center bg-gray-100 border-r border-b-2 border-gray-300 text-sm font-semibold text-gray-700"
            style={{ left: col * CELL_WIDTH, top: 0, width: CELL_WIDTH, height: CELL_HEIGHT }}
          >
            {colNumberToLetter(col + 1)}
          </div>
        ))}
      </div>

      {/* Row headers: pan up and down only */}
      <div
        className="absolute top-0 left-0 z-10"
        style={{
          transform: scaled(0, CELL_HEIGHT * zoom + scrollOffset.y),
          transformOrigin: 'top left',
        }}
      >
        {rows.map((row) => (
          <div
            key={row}
            role="rowheader"
            className="absolute flex items-center justify-center bg-gray-100 border-r-2 border-b border-gray-300 text-sm font-semibold text-gray-700"
            style={{
              left: 0,
              top: row * CELL_HEIGHT,
              width: ROW_HEADER_WIDTH,
              height: CELL_HEIGHT,
            }}
          >
            {row + 1}
          </div>
        ))}
      </div>

      {/* Corner */}
      <div
        className="absolute top-0 left-0 z-20 bg-gray-100 border-r-2 border-b-2 border-gray-300"
        style={{ width: ROW_HEADER_WIDTH * zoom, height: CELL_HEIGHT * zoom }}
      />

      {/* Cell details popover */}
      {cellDetailsPopover && (
        <div
          className="fixed bg-white rounded-lg shadow-2xl p-4 border-2 border-blue-500 z-50 max-w-xs"
          style={{
            left: cellDetailsPopover.position.x + 20,
            top: cellDetailsPopover.position.y + 20,
          }}
          onClick={(event) => event.stopPropagation()}
        >
          <div className="flex justify-between items-start mb-2">
            <h3 className="font-bold text-lg">{cellDetailsPopover.address}</h3>
            <button
              onClick={() => setCellDetailsPopover(null)}
              className="text-gray-500 hover:text-gray-700 text-xl leading-none"
              aria-label="Close details"
            >
              ×
            </button>
          </div>
          <div className="space-y-1 text-sm">
            <p>
              <span className="font-semibold">Value:</span> {cellDetailsPopover.cell.displayText}
            </p>
            {cellDetailsPopover.cell.formula && (
              <p>
                <span className="font-semibold">Formula:</span> {cellDetailsPopover.cell.formula}
              </p>
            )}
            <p>
              <span className="font-semibold">Storage Unit:</span>{' '}
              {cellDetailsPopover.cell.storageUnit || 'None'}
            </p>
            {cellDetailsPopover.cell.displayUnit && (
              <p>
                <span className="font-semibold">Display Unit:</span>{' '}
                {cellDetailsPopover.cell.displayUnit}
              </p>
            )}
            {cellDetailsPopover.cell.warning && (
              <p className="text-orange-600">
                <span className="font-semibold">Warning:</span> {cellDetailsPopover.cell.warning}
              </p>
            )}
          </div>
        </div>
      )}

      {/* Zoom indicator */}
      {zoom !== 1.0 && (
        <div className="absolute bottom-4 right-4 z-20 bg-black bg-opacity-75 text-white px-3 py-1 rounded-full text-sm">
          {Math.round(zoom * 100)}%
        </div>
      )}
    </div>
  );
}
