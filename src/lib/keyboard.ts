// Which key presses belong to the grid.
//
// The grid and the app's shortcuts listen on `document`, so they also hear
// keys typed into the formula bar, a dialog or a menu. Those keys belong to
// the control that has them.

/** Elements that handle their own typing, or contain controls that do. */
const OTHER_CONTROLS = [
  'input',
  'textarea',
  'select',
  '[contenteditable]:not([contenteditable="false"])',
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[role="menu"]',
].join(', ');

/**
 * Whether a key event is meant for another control: its target is (inside)
 * a text field, a select, an editable element, a dialog or a menu, or a
 * modal dialog is open. `ownEditor`, the grid's own cell editor, does not
 * count.
 */
export function isKeyForAnotherControl(event: KeyboardEvent, ownEditor?: Element | null): boolean {
  if (document.querySelector('[aria-modal="true"]')) return true;
  const target = event.target;
  if (!(target instanceof Element)) return false;
  if (ownEditor && target === ownEditor) return false;
  return target.closest(OTHER_CONTROLS) !== null;
}
