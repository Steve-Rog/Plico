/**
 * Paste Stack: the queue of items pasted one after another (`paste_stack` in Rust).
 */

import { TAURI_COMMAND } from "@/constants/commands";
import type { PasteStackStatus, PasteStackView } from "@/types/clipboard";
import { call } from "./core";

/**
 * The stack's items in paste order, decorated like shelf cards.
 */
export const getPasteStack = () => {
  return call<PasteStackView>(
    TAURI_COMMAND.GET_PASTE_STACK,
    "commands:labels.loadPasteStack",
  );
};

/**
 * Whether a stack runs and how many items it holds.
 */
export const getPasteStackStatus = () => {
  return call<PasteStackStatus>(
    TAURI_COMMAND.GET_PASTE_STACK_STATUS,
    "commands:labels.loadPasteStack",
  );
};

/**
 * Starts a stack, or ends the running one.
 */
export const togglePasteStack = () => {
  return call<void>(
    TAURI_COMMAND.TOGGLE_PASTE_STACK,
    "commands:labels.togglePasteStack",
  );
};

/**
 * Ends the stack and closes its panel.
 */
export const closePasteStack = () => {
  return call<void>(
    TAURI_COMMAND.CLOSE_PASTE_STACK,
    "commands:labels.togglePasteStack",
  );
};

/**
 * Adds history items in the order given, starting a stack when none runs.
 */
export const addToPasteStack = (ids: string[]) => {
  return call<number>(
    TAURI_COMMAND.ADD_TO_PASTE_STACK,
    "commands:labels.addToPasteStack",
    { ids },
  );
};

export const removeFromPasteStack = (id: string) => {
  return call<void>(
    TAURI_COMMAND.REMOVE_FROM_PASTE_STACK,
    "commands:labels.editPasteStack",
    { id },
  );
};

export const reversePasteStack = () => {
  return call<void>(
    TAURI_COMMAND.REVERSE_PASTE_STACK,
    "commands:labels.editPasteStack",
  );
};

/**
 * Empties the stack and keeps it running.
 */
export const clearPasteStack = () => {
  return call<void>(
    TAURI_COMMAND.CLEAR_PASTE_STACK,
    "commands:labels.editPasteStack",
  );
};
