// Errors from Tauri commands.
//
// A command rejects with whatever its Rust `Err` serialises to. Older
// commands reject with a plain string; the typed command errors reject with
// `{ "kind": "<snake_case>", "message": "<text>" }`. Code that catches a
// command error reads it through these helpers so both shapes (and a thrown
// `Error`, e.g. from the dialog plugin) give a readable message.

/**
 * The object shape of a typed command error, as read here: `kind` is any
 * string, so an unknown kind still reads. The exact wire type, with the
 * kinds the backend sends, is `CommandErrorData` in `./dtos`.
 */
export interface CommandError {
  kind: string;
  message: string;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

/** Whether `e` has the `{ kind, message }` shape of a typed command error. */
export function isCommandError(e: unknown): e is CommandError {
  return isRecord(e) && typeof e.kind === 'string' && typeof e.message === 'string';
}

/** A human-readable message for anything a command (or other code) threw. */
export function errorMessage(e: unknown): string {
  if (typeof e === 'string') return e;
  if (e instanceof Error) return e.message;
  if (isRecord(e) && typeof e.message === 'string') return e.message;
  if (e === null || e === undefined) return 'Unknown error';
  try {
    const json = JSON.stringify(e);
    if (json !== undefined) return json;
  } catch {
    // Not serialisable (e.g. circular); fall through to String().
  }
  return String(e);
}

/** The error kind of a typed command error, or `undefined` for any other value. */
export function errorKind(e: unknown): string | undefined {
  return isCommandError(e) ? e.kind : undefined;
}
