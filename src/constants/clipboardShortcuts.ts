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

/**
 * Every keyboard shortcut of the clipboard window, for the cheat sheet and Preferences. Text only:
 * the bindings live in `List.tsx`, `Group.tsx`, `Header.tsx` and the `KeyHint`s, and on Windows
 * each key must also be forwarded by the keyboard hook (`keyboard/windows.rs`).
 */
/** Undoes the last delete in the clipboard window; also named in the delete toast. */
export const UNDO_DELETE_KEYS = "CmdOrCtrl+Z";

export const CLIPBOARD_SHORTCUTS: readonly ClipboardShortcut[] = [
  { id: "pasteSelected", keys: "Enter", layouts: BOTH },
  { id: "pasteSelectedPlain", keys: "Shift+Enter", layouts: BOTH },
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
  { id: "copySelected", keys: "CmdOrCtrl+C", layouts: BOTH },
  { id: "openSelected", keys: "CmdOrCtrl+O", layouts: BOTH },
  { id: "editSelected", keys: "CmdOrCtrl+E", layouts: BOTH },
  { id: "noteSelected", keys: "CmdOrCtrl+M", layouts: BOTH },
  { id: "favoriteSelected", keys: "CmdOrCtrl+D", layouts: BOTH },
  { id: "pinSelected", keys: "CmdOrCtrl+T", layouts: BOTH },
  { id: "deleteSelected", keys: ["CmdOrCtrl", "Backspace"], layouts: BOTH },
  { id: "undoDelete", keys: UNDO_DELETE_KEYS, layouts: BOTH },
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
 * The shortcuts bound in one layout, in cheat-sheet order.
 */
export const getClipboardShortcuts = (layout: ClipboardLayout) => {
  return CLIPBOARD_SHORTCUTS.filter((shortcut) => {
    return shortcut.layouts.includes(layout);
  });
};
