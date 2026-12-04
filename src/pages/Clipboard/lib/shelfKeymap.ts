/**
 * Which shortcut a key press means in the clipboard window, as pure functions over the event and
 * a few facts read from the page. One table for both platforms: on Windows the keys come from the
 * Rust keyboard hook as synthetic events and reach the same resolvers.
 *
 * The ids are the ones of `CLIPBOARD_SHORTCUTS` (cheat sheet and Preferences), so the text there
 * and the bindings here can be checked against each other. The order of the checks is the order
 * the list handler always used: earlier keys win.
 */

import type { ShelfShortcuts } from "@/types/settings";

type KeyFields = Pick<
  KeyboardEvent,
  "altKey" | "code" | "ctrlKey" | "key" | "metaKey" | "shiftKey"
>;

export interface ListKeyContext {
  /** The focused search box has text: Home / End move its caret (macOS; on Windows it has none). */
  caretInSearch: boolean;
  /** ⌘ / Ctrl + lowercase letter → card action, from the user's keys (`buildCommandLetterActions`). */
  commandLetters: ReadonlyMap<string, CommandLetterId>;
  /** The list has at least one item; most keys need one. */
  hasItems: boolean;
  isMac: boolean;
  /** Paste-style horizontal shelf (←/→ move between cards) instead of the vertical list. */
  isShelf: boolean;
  /** ⌘C belongs to the browser: a text field or a text selection is the target. */
  nativeCopy: boolean;
  /** ⌘A belongs to a text field with text in it: the native select all. */
  nativeSelectAll: boolean;
  /** A query is being typed, so Space types a space instead of previewing. */
  typingQuery: boolean;
  /** ⌘Z belongs to a text field with text in it: the native text undo. */
  undoInTextField: boolean;
}

/** List shortcuts that need nothing but their id. */
type PlainListKeyId =
  | "closePreviewFilterWindow"
  | "copySelected"
  | "deleteSelected"
  | "editSelected"
  | "favoriteSelected"
  | "noteSelected"
  | "openSelected"
  | "pinSelected"
  | "openMenu"
  | "pasteAsMenu"
  | "previewSelected"
  | "selectAll"
  | "undoDelete";

export type ListKeyAction =
  | { id: PlainListKeyId }
  | { id: "pasteSelected"; plain: boolean }
  | { direction: -1 | 1; id: "navigate" }
  | { direction: -1 | 1; id: "page" }
  | { id: "jump"; to: "first" | "last" };

export interface GroupKeyContext {
  /** The lowercase letter of ⌘ / Ctrl + key that switches the range; "" when it has none. */
  rangeLetter: string;
  /** The target is a text field the tab bar never reacts to (any but the shelf search box). */
  ignoredTarget: boolean;
  /** The target is any text field, the search box included: ←/→ move its caret. */
  editableTarget: boolean;
  isMac: boolean;
  isShelf: boolean;
}

export type GroupKeyAction =
  | { id: "toggleRange" }
  | { direction: -1 | 1; id: "switchCategory" }
  | { id: "switchCustomGroup"; reverse: boolean };

/**
 * The platform's command modifier: ⌘ on macOS, Ctrl on Windows.
 */
export function hasCommandModifier(
  event: Pick<KeyboardEvent, "ctrlKey" | "metaKey">,
  isMac: boolean,
) {
  return isMac ? event.metaKey : event.ctrlKey;
}

/**
 * Whether this is the Space key, including old WebKit's "Spacebar" name.
 */
export function isSpaceKey(event: Pick<KeyboardEvent, "code" | "key">) {
  return (
    event.key === " " ||
    event.key === "Space" ||
    event.key === "Spacebar" ||
    event.code === "Space"
  );
}

/**
 * The list shortcut for a key down, or null when the list ignores the key.
 */
export function resolveListKey(
  event: KeyFields,
  context: ListKeyContext,
): ListKeyAction | null {
  const command = hasCommandModifier(event, context.isMac);
  const letter = event.key.toLowerCase();

  if (event.key === "Escape") return { id: "closePreviewFilterWindow" };

  // ⌘Z works even when the list is now empty.
  if (command && letter === "z") {
    return context.undoInTextField ? null : { id: "undoDelete" };
  }

  if (!context.hasItems) return null;

  // ⌥ / Alt+Enter alone opens the "paste as" menu (Markdown, code block, ...).
  if (event.key === "Enter" && event.altKey && !command && !event.shiftKey) {
    return { id: "pasteAsMenu" };
  }

  // Paste-style: Shift+Enter (or Ctrl/⌘+Enter) pastes as plain text.
  if (event.key === "Enter") {
    return { id: "pasteSelected", plain: command || event.shiftKey };
  }

  if (isSpaceKey(event) && !context.typingQuery) {
    return { id: "previewSelected" };
  }

  if (command && (event.key === "Backspace" || event.key === "Delete")) {
    return { id: "deleteSelected" };
  }

  // Windows: plain Delete removes the card, as in Explorer, but never while a query is typed.
  // On macOS ⌘⌫ stays the only key.
  if (!context.isMac && !command && event.key === "Delete") {
    return context.typingQuery ? null : { id: "deleteSelected" };
  }

  if (command && letter === "a" && !event.shiftKey) {
    return context.nativeSelectAll ? null : { id: "selectAll" };
  }

  if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
    return { id: "openMenu" };
  }

  if (command && letter === "c" && !context.nativeCopy) {
    return { id: "copySelected" };
  }

  if (command) {
    const id = context.commandLetters.get(letter);
    if (id) return { id };
  }

  return (
    resolveJump(event.key, context.caretInSearch) ??
    resolveNavigation(event.key, context.isShelf)
  );
}

/**
 * The tab-bar shortcut for a key down, or null when the tab bar ignores the key.
 */
export function resolveGroupKey(
  event: KeyFields,
  context: GroupKeyContext,
): GroupKeyAction | null {
  if (context.ignoredTarget) return null;

  // The platform's modifier only: with a user-chosen letter, Ctrl+letter on macOS is a caret
  // binding of the search box (Ctrl+E, Ctrl+N, ...), not the range toggle.
  const command = hasCommandModifier(event, context.isMac);

  if (
    command &&
    context.rangeLetter &&
    event.key.toLowerCase() === context.rangeLetter
  ) {
    return { id: "toggleRange" };
  }

  // In the shelf ←/→ move between cards, so they never switch the category there.
  if (
    !context.isShelf &&
    (event.key === "ArrowLeft" || event.key === "ArrowRight") &&
    !context.editableTarget
  ) {
    return {
      direction: event.key === "ArrowLeft" ? -1 : 1,
      id: "switchCategory",
    };
  }

  if (event.key !== "Tab") return null;

  return { id: "switchCustomGroup", reverse: event.shiftKey };
}

/** The card actions with an editable ⌘ / Ctrl letter. */
type CommandLetterId = Extract<
  PlainListKeyId,
  | "editSelected"
  | "favoriteSelected"
  | "noteSelected"
  | "openSelected"
  | "pinSelected"
>;

const COMMAND_LETTER_IDS: readonly CommandLetterId[] = [
  "openSelected",
  "editSelected",
  "noteSelected",
  "favoriteSelected",
  "pinSelected",
];

/**
 * ⌘ / Ctrl + letter shortcuts on the active card, from the user's keys: lowercase letter → id.
 * Fixed keys (C, Z, Backspace) are checked before this map, and Rust never saves a reserved letter
 * here, so a remap cannot shadow them.
 */
export function buildCommandLetterActions(shelf: ShelfShortcuts) {
  const actions = new Map<string, CommandLetterId>();
  for (const id of COMMAND_LETTER_IDS) {
    const letter = shelf[id];
    if (letter) actions.set(letter.toLowerCase(), id);
  }

  return actions;
}

/**
 * Home / End go to the first / last card and PgUp / PgDn move by a page. Home / End stay with
 * the search box caret while it has text.
 */
function resolveJump(
  key: string,
  caretInSearch: boolean,
): ListKeyAction | null {
  if (key === "PageUp" || key === "PageDown") {
    return { direction: key === "PageUp" ? -1 : 1, id: "page" };
  }

  if (caretInSearch || (key !== "Home" && key !== "End")) return null;

  return { id: "jump", to: key === "Home" ? "first" : "last" };
}

/**
 * ↑/↓ move in the list; in the shelf ←/→ do too (↑/↓ keep working there).
 */
function resolveNavigation(
  key: string,
  isShelf: boolean,
): ListKeyAction | null {
  if (key === "ArrowUp" || (isShelf && key === "ArrowLeft")) {
    return { direction: -1, id: "navigate" };
  }

  if (key === "ArrowDown" || (isShelf && key === "ArrowRight")) {
    return { direction: 1, id: "navigate" };
  }

  return null;
}
