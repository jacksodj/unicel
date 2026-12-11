import { describe, expect, it } from 'vitest';
import { colLetterToNumber, colNumberToLetter, getCellAddress, parseCellAddress } from './address';

describe('column letters', () => {
  it.each([
    [1, 'A'],
    [2, 'B'],
    [26, 'Z'],
    [27, 'AA'],
    [52, 'AZ'],
    [53, 'BA'],
    [702, 'ZZ'],
    [703, 'AAA'],
    [16384, 'XFD'],
  ])('%i <-> %s', (num, letter) => {
    expect(colNumberToLetter(num)).toBe(letter);
    expect(colLetterToNumber(letter)).toBe(num);
  });

  it('gives an empty string below column 1', () => {
    expect(colNumberToLetter(0)).toBe('');
    expect(colNumberToLetter(-3)).toBe('');
  });

  it('round-trips the first thousand columns', () => {
    for (let n = 1; n <= 1000; n++) {
      expect(colLetterToNumber(colNumberToLetter(n))).toBe(n);
    }
  });
});

describe('cell addresses', () => {
  it('joins a column and a row', () => {
    expect(getCellAddress('B', 3)).toBe('B3');
    expect(getCellAddress('AA', 100)).toBe('AA100');
  });

  it('parses upper-case A1 notation', () => {
    expect(parseCellAddress('A1')).toEqual({ col: 'A', row: 1 });
    expect(parseCellAddress('AB123')).toEqual({ col: 'AB', row: 123 });
  });

  it.each(['', 'a1', 'A', '1', 'A1B', '$A$1', 'Sheet1!A1', ' A1'])('rejects %j', (address) => {
    expect(parseCellAddress(address)).toBeNull();
  });
});
