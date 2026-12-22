import type { ShelfShortcuts } from "@/types/settings";
import type { ShortcutPattern } from "@/utils/shortcut";

export interface ClipboardShortcut {
  /** Stable id: the label is `clipboard:shortcuts.<id>`, Preferences rows use it in their id. */
  id: string;
  /** The keys in press order; "/" separates alternatives. */
  keys: ShortcutPattern;
}

/** Undoes the last delete in the clipboard window; also named in the delete toast. */
export const UNDO_DELETE_KEYS = "CmdOrCtrl+Z";

/**
 * Every keyboard shortcut of the clipboard window, as Preferences lists them. Text only:
 * the bindings live in `lib/shelfKeymap.ts`, `Group.tsx`, `Header.tsx` and the `KeyHint`s, and on
 * Windows each key must also be forwarded by the keyboard hook (`keyboard/windows.rs`). The keys
 * of the editable ids (`EDITABLE_SHELF_SHORTCUT_IDS`) are the defaults: the real ones come from
 * `settings.shortcuts.shelf`.
 */
export const CLIPBOARD_SHORTCUTS: readonly ClipboardShortcut[] = [
  { id: "pasteSelected", keys: "Enter" },
  { id: "pasteSelectedPlain", keys: "Shift+Enter" },
  { id: "pasteAsMenu", keys: "Alt+Enter" },
  { id: "turnCard", keys: ["Alt", "ArrowLeft", "/", "ArrowRight"] },
  { id: "pasteNth", keys: ["CmdOrCtrl", "1-0"] },
  { id: "previewSelected", keys: "Space" },
  {
    id: "navigateCards",
    keys: ["ArrowLeft", "/", "ArrowRight"],
  },
  {
    id: "multiSelect",
    keys: ["Shift", "ArrowLeft", "/", "ArrowRight"],
  },
  { id: "jumpToEdge", keys: ["Home", "/", "End"] },
  { id: "toggleOverview", keys: "CmdOrCtrl+ArrowUp" },
  { id: "pageCards", keys: ["PageUp", "/", "PageDown"] },
  { id: "selectAll", keys: "CmdOrCtrl+A" },
  { id: "copySelected", keys: "CmdOrCtrl+C" },
  { id: "openSelected", keys: "CmdOrCtrl+O" },
  { id: "editSelected", keys: "CmdOrCtrl+E" },
  { id: "noteSelected", keys: "CmdOrCtrl+M" },
  { id: "favoriteSelected", keys: "CmdOrCtrl+D" },
  { id: "pinSelected", keys: "CmdOrCtrl+T" },
  { id: "deleteSelected", keys: ["CmdOrCtrl", "Backspace"] },
  { id: "undoDelete", keys: UNDO_DELETE_KEYS },
  { id: "openMenu", keys: "Shift+F10" },
  { id: "focusSearch", keys: "CmdOrCtrl+F" },
  { id: "toggleRange", keys: "CmdOrCtrl+Q" },
  {
    id: "switchView",
    keys: ["CmdOrCtrl", "ArrowLeft", "/", "ArrowRight", "/", "Tab"],
  },
  { id: "createGroup", keys: "CmdOrCtrl+N" },
  { id: "pinWindow", keys: "CmdOrCtrl+P" },
  { id: "openPreference", keys: "CmdOrCtrl+," },
  { id: "closePreviewFilterWindow", keys: "Escape" },
];

/**
 * The ⌘ / Ctrl actions whose letter the user can change in Preferences, in Preferences order.
 * Same ids and order as Rust `settings::ShelfShortcuts::entries`.
 */
export const EDITABLE_SHELF_SHORTCUT_IDS = [
  "openSelected",
  "editSelected",
  "noteSelected",
  "favoriteSelected",
  "pinSelected",
  "toggleRange",
  "createGroup",
  "pinWindow",
] as const satisfies readonly (keyof ShelfShortcuts)[];

export type EditableShelfShortcutId =
  (typeof EDITABLE_SHELF_SHORTCUT_IDS)[number];

/** Today's keys, the defaults of `settings.shortcuts.shelf` (Rust `ShelfShortcuts::default`). */
export const DEFAULT_SHELF_SHORTCUTS: ShelfShortcuts = {
  createGroup: "N",
  editSelected: "E",
  favoriteSelected: "D",
  noteSelected: "M",
  openSelected: "O",
  pinSelected: "T",
  pinWindow: "P",
  toggleRange: "Q",
};

/**
 * Letters the clipboard window keeps (copy, undo delete, search) or leaves to text
 * editing in its search box (select all, paste, cut): never assignable. Matches Rust
 * `RESERVED_SHELF_LETTERS`.
 */
export const RESERVED_SHELF_LETTERS: readonly string[] = [
  "A",
  "C",
  "F",
  "V",
  "X",
  "Z",
];

/** Why a letter cannot go to an editable action: fixed, or the other action that has it. */
export type ShelfLetterConflict =
  | { kind: "reserved" }
  | { kind: "taken"; id: EditableShelfShortcutId };

/**
 * Whether `letter` (uppercase) can be the key of `id`, with the reason when it cannot.
 */
export const findShelfLetterConflict = (
  shelf: ShelfShortcuts,
  id: EditableShelfShortcutId,
  letter: string,
): ShelfLetterConflict | null => {
  if (RESERVED_SHELF_LETTERS.includes(letter)) return { kind: "reserved" };

  const other = EDITABLE_SHELF_SHORTCUT_IDS.find((otherId) => {
    return otherId !== id && shelf[otherId] === letter;
  });

  return other ? { id: other, kind: "taken" } : null;
};

/**
 * Whether a shortcut id is one of the editable ⌘ / Ctrl actions.
 */
export const isEditableShelfShortcutId = (
  id: string,
): id is EditableShelfShortcutId => {
  return (EDITABLE_SHELF_SHORTCUT_IDS as readonly string[]).includes(id);
};
