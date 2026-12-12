// A tiny stand-in for the Tauri command layer, for hook tests. Each test
// file mocks `@tauri-apps/api/core` with a hoisted `invoke` mock and hands
// it to `answerCommands` with what each command should answer.
import type { Mock } from 'vitest';

/** A command's arguments, as `invoke` receives them. */
export type CommandArgs = Record<string, unknown> | undefined;

/** A command's answer: a value, or a function of its arguments (which may throw). */
export type Answer = ((args: CommandArgs) => unknown) | string | number | boolean | null | object;

/** Make `invoke` answer each command from `answers`; any other command rejects. */
export function answerCommands(invoke: Mock, answers: Record<string, Answer>): void {
  invoke.mockReset();
  invoke.mockImplementation(async (command: string, args?: CommandArgs) => {
    if (!(command in answers)) throw `unexpected command ${command}`;
    const answer = answers[command];
    return typeof answer === 'function' ? answer(args) : answer;
  });
}

/** The commands `invoke` was called with, in order. */
export function commandNames(invoke: Mock): string[] {
  return invoke.mock.calls.map(([command]) => String(command));
}
