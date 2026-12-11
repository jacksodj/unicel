import { describe, expect, it } from 'vitest';
import { errorKind, errorMessage, isCommandError } from './errors';

describe('errorMessage', () => {
  it('returns a string error as is (the current backend shape)', () => {
    expect(errorMessage('No workbook loaded')).toBe('No workbook loaded');
  });

  it('returns the message of a typed command error', () => {
    expect(errorMessage({ kind: 'not_found', message: 'Sheet 3 does not exist' })).toBe(
      'Sheet 3 does not exist'
    );
  });

  it('returns the message of an Error', () => {
    expect(errorMessage(new Error('dialog failed'))).toBe('dialog failed');
  });

  it('uses a message field even without a kind', () => {
    expect(errorMessage({ message: 'partial' })).toBe('partial');
  });

  it('serialises other objects instead of printing [object Object]', () => {
    expect(errorMessage({ code: 7 })).toBe('{"code":7}');
  });

  it('handles numbers, null and undefined', () => {
    expect(errorMessage(42)).toBe('42');
    expect(errorMessage(null)).toBe('Unknown error');
    expect(errorMessage(undefined)).toBe('Unknown error');
  });

  it('falls back to String() for values JSON cannot serialise', () => {
    const circular: Record<string, unknown> = {};
    circular.self = circular;
    expect(errorMessage(circular)).toBe('[object Object]');
  });
});

describe('errorKind', () => {
  it('returns the kind of a typed command error', () => {
    expect(errorKind({ kind: 'invalid_input', message: 'bad address' })).toBe('invalid_input');
  });

  it('is undefined for strings, Errors and objects without both fields', () => {
    expect(errorKind('No workbook loaded')).toBeUndefined();
    expect(errorKind(new Error('x'))).toBeUndefined();
    expect(errorKind({ kind: 'io' })).toBeUndefined();
    expect(errorKind({ kind: 3, message: 'x' })).toBeUndefined();
    expect(errorKind(null)).toBeUndefined();
  });
});

describe('isCommandError', () => {
  it('recognises only { kind: string, message: string }', () => {
    expect(isCommandError({ kind: 'io', message: 'disk full' })).toBe(true);
    expect(isCommandError({ message: 'disk full' })).toBe(false);
    expect(isCommandError('io')).toBe(false);
  });
});
