// Cell address and column-letter helpers (A1 notation, 1-based).

import type { CellAddress } from '../types/workbook';

/** 1 -> "A", 26 -> "Z", 27 -> "AA". Returns '' for numbers below 1. */
export function colNumberToLetter(num: number): string {
  let letter = '';
  while (num > 0) {
    const remainder = (num - 1) % 26;
    letter = String.fromCharCode(65 + remainder) + letter;
    num = Math.floor((num - 1) / 26);
  }
  return letter;
}

/** "A" -> 1, "Z" -> 26, "AA" -> 27. Expects upper-case letters. */
export function colLetterToNumber(letter: string): number {
  let num = 0;
  for (let i = 0; i < letter.length; i++) {
    num = num * 26 + (letter.charCodeAt(i) - 64);
  }
  return num;
}

/** ("B", 3) -> "B3". */
export function getCellAddress(col: string, row: number): string {
  return `${col}${row}`;
}

/** "B3" -> { col: "B", row: 3 }; null for anything that is not upper-case A1 notation. */
export function parseCellAddress(address: string): CellAddress | null {
  const match = address.match(/^([A-Z]+)(\d+)$/);
  if (!match || !match[1] || !match[2]) return null;
  return {
    col: match[1],
    row: parseInt(match[2], 10),
  };
}
