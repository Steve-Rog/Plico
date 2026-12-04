import { proxy } from "valtio";

interface ShelfDialogState {
  /** Dialogs open in this window (note, pinboard, confirmations); they can stack. */
  openCount: number;
}

/**
 * Dialogs open over the shelf. While one is open it owns the keyboard: the shelf shortcuts,
 * type-to-search and the quiet search refocus stand aside, and on Windows the shelf stays
 * focusable so Enter / Esc reach the dialog instead of the keyboard hook.
 */
export const shelfDialogState = proxy<ShelfDialogState>({ openCount: 0 });

export const isShelfDialogOpen = () => {
  return shelfDialogState.openCount > 0;
};

/**
 * Registers an open dialog; call the returned function once when it closes. Calling it twice is
 * harmless, so a close path that runs more than once cannot hide another dialog.
 */
export const registerShelfDialog = () => {
  shelfDialogState.openCount += 1;

  let closed = false;

  return () => {
    if (closed) return;

    closed = true;
    shelfDialogState.openCount = Math.max(0, shelfDialogState.openCount - 1);
  };
};
