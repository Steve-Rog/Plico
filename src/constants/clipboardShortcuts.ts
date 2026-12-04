import type { ShelfShortcuts } from "@/types/settings";
import type { ShortcutPattern } from "@/utils/shortcut";

/** "shelf" is the Paste-style bottom bar, "list" the vertical window. */
export type ClipboardLayout = "shelf" | "list";

export interface ClipboardShortcut {
  /** Stable id: the label is `clipboard:shortcuts.<id>`, Preferences rows use it in their id. */
  id: string;
  /** The keys in press order; "/" separates alternatives. */
  keys: ShortcutPattern;
  /** The layouts where the key is bound. */
  layouts: readonly ClipboardLayout[];
}

const BOTH: readonly ClipboardLayout[] = ["shelf", "list"];

/** Undoes the last delete in the clipboard window; also named in the delete toast. */
export const UNDO_DELETE_KEYS = "CmdOrCtrl+Z";

/**
 * Every keyboard shortcut of the clipboard window, for the cheat sheet and Preferences. Text only:
 * the bindings live in `lib/shelfKeymap.ts`, `Group.tsx`, `Header.tsx` and the `KeyHint`s, and on
 * Windows each key must also be forwarded by the keyboard hook (`keyboard/windows.rs`). The keys
 * of the editable ids (`EDITABLE_SHELF_SHORTCUT_IDS`) are the defaults: the real ones come from
 * `settings.shortcuts.shelf` (`getClipboardShortcuts`).
 */
export const CLIPBOARD_SHORTCUTS: readonly ClipboardShortcut[] = [
  { id: "pasteSelected", keys: "Enter", layouts: BOTH },
  { id: "pasteSelectedPlain", keys: "Shift+Enter", layouts: BOTH },
  { id: "pasteAsMenu", keys: "Alt+Enter", layouts: BOTH },
  { id: "pasteNth", keys: ["CmdOrCtrl", "1-0"], layouts: BOTH },
  { id: "previewSelected", keys: "Space", layouts: BOTH },
  {
    id: "navigateCards",
    keys: ["ArrowLeft", "/", "ArrowRight"],
    layouts: ["shelf"],
  },
  { id: "navigate", keys: ["ArrowUp", "/", "ArrowDown"], layouts: ["list"] },
  {
    id: "multiSelect",
    keys: ["Shift", "ArrowLeft", "/", "ArrowRight"],
    layouts: ["shelf"],
  },
  { id: "jumpToEdge", keys: ["Home", "/", "End"], layouts: BOTH },
  { id: "pageCards", keys: ["PageUp", "/", "PageDown"], layouts: BOTH },
  { id: "selectAll", keys: "CmdOrCtrl+A", layouts: BOTH },
  { id: "copySelected", keys: "CmdOrCtrl+C", layouts: BOTH },
  { id: "openSelected", keys: "CmdOrCtrl+O", layouts: BOTH },
  { id: "editSelected", keys: "CmdOrCtrl+E", layouts: BOTH },
  { id: "noteSelected", keys: "CmdOrCtrl+M", layouts: BOTH },
  { id: "favoriteSelected", keys: "CmdOrCtrl+D", layouts: BOTH },
  { id: "pinSelected", keys: "CmdOrCtrl+T", layouts: BOTH },
  { id: "deleteSelected", keys: ["CmdOrCtrl", "Backspace"], layouts: BOTH },
  { id: "undoDelete", keys: UNDO_DELETE_KEYS, layouts: BOTH },
  { id: "openMenu", keys: "Shift+F10", layouts: BOTH },
  { id: "focusSearch", keys: "CmdOrCtrl+F", layouts: BOTH },
  { id: "toggleRange", keys: "CmdOrCtrl+Q", layouts: BOTH },
  {
    id: "switchCategory",
    keys: ["ArrowLeft", "/", "ArrowRight"],
    layouts: ["list"],
  },
  {
    id: "switchCustomGroup",
    keys: ["Tab", "/", "Shift", "Tab"],
    layouts: BOTH,
  },
  { id: "createGroup", keys: "CmdOrCtrl+N", layouts: BOTH },
  { id: "pinWindow", keys: "CmdOrCtrl+P", layouts: BOTH },
  { id: "showShortcuts", keys: "CmdOrCtrl+K", layouts: ["list"] },
  { id: "openPreference", keys: "CmdOrCtrl+,", layouts: BOTH },
  { id: "closePreviewFilterWindow", keys: "Escape", layouts: BOTH },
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
 * Letters the clipboard window keeps (copy, undo delete, search, cheat sheet) or leaves to text
 * editing in its search box (select all, paste, cut): never assignable. Matches Rust
 * `RESERVED_SHELF_LETTERS`.
 */
export const RESERVED_SHELF_LETTERS: readonly string[] = [
  "A",
  "C",
  "F",
  "K",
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

/**
 * The shortcuts bound in one layout, in cheat-sheet order, with the user's letters for the
 * editable actions; an action without a key is left out.
 */
export const getClipboardShortcuts = (
  layout: ClipboardLayout,
  shelf: ShelfShortcuts = DEFAULT_SHELF_SHORTCUTS,
) => {
  return CLIPBOARD_SHORTCUTS.filter((shortcut) => {
    return shortcut.layouts.includes(layout);
  }).flatMap((shortcut) => {
    if (!isEditableShelfShortcutId(shortcut.id)) return [shortcut];

    const letter = shelf[shortcut.id];
    if (!letter) return [];

    return [{ ...shortcut, keys: `CmdOrCtrl+${letter}` }];
  });
};
