import { describe, expect, it } from "vitest";
import {
  CLIPBOARD_SHORTCUTS,
  DEFAULT_SHELF_SHORTCUTS,
  findShelfLetterConflict,
  getClipboardShortcuts,
} from "@/constants/clipboardShortcuts";
import {
  buildCommandLetterActions,
  type GroupKeyContext,
  hasCommandModifier,
  isSpaceKey,
  type ListKeyContext,
  resolveGroupKey,
  resolveListKey,
} from "./shelfKeymap";

const key = (
  value: string,
  modifiers: Partial<
    Pick<KeyboardEvent, "altKey" | "code" | "ctrlKey" | "metaKey" | "shiftKey">
  > = {},
) => {
  return {
    altKey: false,
    code: "",
    ctrlKey: false,
    key: value,
    metaKey: false,
    shiftKey: false,
    ...modifiers,
  };
};

const mac: ListKeyContext = {
  caretInSearch: false,
  commandLetters: buildCommandLetterActions(DEFAULT_SHELF_SHORTCUTS),
  hasItems: true,
  isMac: true,
  isShelf: true,
  nativeCopy: false,
  nativeSelectAll: false,
  typingQuery: false,
  undoInTextField: false,
};
const win: ListKeyContext = { ...mac, isMac: false };
const cmd = { metaKey: true };
const ctrl = { ctrlKey: true };

describe("resolveListKey", () => {
  it.each([
    ["Escape", {}, { id: "closePreviewFilterWindow" }],
    ["z", cmd, { id: "undoDelete" }],
    ["Enter", {}, { id: "pasteSelected", plain: false }],
    ["Enter", { shiftKey: true }, { id: "pasteSelected", plain: true }],
    ["Enter", cmd, { id: "pasteSelected", plain: true }],
    [" ", {}, { id: "previewSelected" }],
    ["Backspace", cmd, { id: "deleteSelected" }],
    ["Delete", cmd, { id: "deleteSelected" }],
    ["c", cmd, { id: "copySelected" }],
    ["o", cmd, { id: "openSelected" }],
    ["d", cmd, { id: "favoriteSelected" }],
    ["D", { ...cmd, shiftKey: true }, { id: "favoriteSelected" }],
    ["t", cmd, { id: "pinSelected" }],
    ["e", cmd, { id: "editSelected" }],
    ["m", cmd, { id: "noteSelected" }],
    ["ArrowLeft", {}, { direction: -1, id: "navigate" }],
    ["ArrowRight", {}, { direction: 1, id: "navigate" }],
    ["ArrowUp", {}, { direction: -1, id: "navigate" }],
    ["ArrowDown", { shiftKey: true }, { direction: 1, id: "navigate" }],
  ])("macOS shelf: %s %o", (value, modifiers, expected) => {
    expect(resolveListKey(key(value, modifiers), mac)).toEqual(expected);
  });

  it("uses Ctrl on Windows and ignores ⌘ there", () => {
    expect(resolveListKey(key("d", ctrl), win)).toEqual({
      id: "favoriteSelected",
    });
    expect(resolveListKey(key("d", cmd), win)).toBeNull();
    expect(resolveListKey(key("d", ctrl), mac)).toBeNull();
  });

  it("leaves ←/→ to the tab bar in the vertical list", () => {
    const list = { ...mac, isShelf: false };

    expect(resolveListKey(key("ArrowLeft"), list)).toBeNull();
    expect(resolveListKey(key("ArrowUp"), list)).toEqual({
      direction: -1,
      id: "navigate",
    });
  });

  it("keeps Esc and ⌘Z working on an empty list, nothing else", () => {
    const empty = { ...mac, hasItems: false };

    expect(resolveListKey(key("Escape"), empty)).toEqual({
      id: "closePreviewFilterWindow",
    });
    expect(resolveListKey(key("z", cmd), empty)).toEqual({ id: "undoDelete" });
    expect(resolveListKey(key("Enter"), empty)).toBeNull();
    expect(resolveListKey(key("ArrowRight"), empty)).toBeNull();
  });

  it("leaves text keys to the text field", () => {
    expect(
      resolveListKey(key("z", cmd), { ...mac, undoInTextField: true }),
    ).toBeNull();
    expect(
      resolveListKey(key("c", cmd), { ...mac, nativeCopy: true }),
    ).toBeNull();
    expect(resolveListKey(key(" "), { ...mac, typingQuery: true })).toBeNull();
  });

  it("selects all cards with ⌘A unless a text field with text owns it", () => {
    expect(resolveListKey(key("a", cmd), mac)).toEqual({ id: "selectAll" });
    expect(resolveListKey(key("a", ctrl), win)).toEqual({ id: "selectAll" });
    expect(
      resolveListKey(key("a", cmd), { ...mac, nativeSelectAll: true }),
    ).toBeNull();
  });

  it("jumps with Home / End and pages with PgUp / PgDn", () => {
    expect(resolveListKey(key("Home"), mac)).toEqual({
      id: "jump",
      to: "first",
    });
    expect(resolveListKey(key("End"), win)).toEqual({ id: "jump", to: "last" });
    expect(resolveListKey(key("PageDown"), mac)).toEqual({
      direction: 1,
      id: "page",
    });
    expect(resolveListKey(key("PageUp"), mac)).toEqual({
      direction: -1,
      id: "page",
    });
    expect(
      resolveListKey(key("Home"), { ...mac, caretInSearch: true }),
    ).toBeNull();
  });

  it("deletes with plain Delete on Windows only", () => {
    expect(resolveListKey(key("Delete"), win)).toEqual({
      id: "deleteSelected",
    });
    expect(resolveListKey(key("Delete"), mac)).toBeNull();
    expect(
      resolveListKey(key("Delete"), { ...win, typingQuery: true }),
    ).toBeNull();
  });

  it("opens the paste-as menu with Alt+Enter only", () => {
    expect(resolveListKey(key("Enter", { altKey: true }), mac)).toEqual({
      id: "pasteAsMenu",
    });
    expect(resolveListKey(key("Enter", { altKey: true }), win)).toEqual({
      id: "pasteAsMenu",
    });
    expect(
      resolveListKey(key("Enter", { altKey: true, shiftKey: true }), mac),
    ).toEqual({ id: "pasteSelected", plain: true });
    expect(
      resolveListKey(key("Enter", { altKey: true, metaKey: true }), mac),
    ).toEqual({ id: "pasteSelected", plain: true });
    expect(resolveListKey(key("Enter"), mac)).toEqual({
      id: "pasteSelected",
      plain: false,
    });
  });

  it("opens the card menu with the Menu key or Shift+F10", () => {
    expect(resolveListKey(key("ContextMenu"), win)).toEqual({
      id: "openMenu",
    });
    expect(resolveListKey(key("F10", { shiftKey: true }), mac)).toEqual({
      id: "openMenu",
    });
    expect(resolveListKey(key("F10"), mac)).toBeNull();
  });

  it("ignores plain letters and unknown keys", () => {
    expect(resolveListKey(key("d"), mac)).toBeNull();
    expect(resolveListKey(key("x", cmd), mac)).toBeNull();
    expect(resolveListKey(key("Tab"), mac)).toBeNull();
  });
});

describe("resolveGroupKey", () => {
  const shelf: GroupKeyContext = {
    editableTarget: false,
    ignoredTarget: false,
    isMac: true,
    isShelf: true,
    rangeLetter: "q",
  };

  it("toggles the range with the platform modifier only", () => {
    expect(resolveGroupKey(key("q", cmd), shelf)).toEqual({
      id: "toggleRange",
    });
    expect(resolveGroupKey(key("Q", ctrl), shelf)).toBeNull();
    expect(resolveGroupKey(key("Q", ctrl), { ...shelf, isMac: false })).toEqual(
      { id: "toggleRange" },
    );
  });

  it("cycles pinboards with Tab / Shift+Tab", () => {
    expect(resolveGroupKey(key("Tab"), shelf)).toEqual({
      id: "switchCustomGroup",
      reverse: false,
    });
    expect(resolveGroupKey(key("Tab", { shiftKey: true }), shelf)).toEqual({
      id: "switchCustomGroup",
      reverse: true,
    });
  });

  it("switches the category with ←/→ only in the vertical list, outside text fields", () => {
    const list = { ...shelf, isShelf: false };

    expect(resolveGroupKey(key("ArrowLeft"), shelf)).toBeNull();
    expect(resolveGroupKey(key("ArrowLeft"), list)).toEqual({
      direction: -1,
      id: "switchCategory",
    });
    expect(
      resolveGroupKey(key("ArrowRight"), { ...list, editableTarget: true }),
    ).toBeNull();
  });

  it("ignores every key in an ignored text field", () => {
    expect(
      resolveGroupKey(key("Tab"), { ...shelf, ignoredTarget: true }),
    ).toBeNull();
  });
});

describe("user letters", () => {
  const remapped = {
    ...DEFAULT_SHELF_SHORTCUTS,
    noteSelected: "",
    pinSelected: "G",
    toggleRange: "R",
  };
  const context: ListKeyContext = {
    ...mac,
    commandLetters: buildCommandLetterActions(remapped),
  };

  it("binds an action to its new letter and frees the old one", () => {
    expect(resolveListKey(key("g", cmd), context)).toEqual({
      id: "pinSelected",
    });
    expect(resolveListKey(key("t", cmd), context)).toBeNull();
    expect(resolveListKey(key("m", cmd), context)).toBeNull();
  });

  it("keeps the fixed keys whatever the map says", () => {
    const hostile: ListKeyContext = {
      ...mac,
      commandLetters: new Map([
        ["c", "pinSelected"],
        ["z", "pinSelected"],
      ]),
    };

    expect(resolveListKey(key("c", cmd), hostile)).toEqual({
      id: "copySelected",
    });
    expect(resolveListKey(key("z", cmd), hostile)).toEqual({
      id: "undoDelete",
    });
  });

  it("moves the range toggle and drops it with no letter", () => {
    const group: GroupKeyContext = {
      editableTarget: false,
      ignoredTarget: false,
      isMac: true,
      isShelf: true,
      rangeLetter: "r",
    };

    expect(resolveGroupKey(key("r", cmd), group)).toEqual({
      id: "toggleRange",
    });
    expect(resolveGroupKey(key("q", cmd), group)).toBeNull();
    expect(
      resolveGroupKey(key("q", cmd), { ...group, rangeLetter: "" }),
    ).toBeNull();
  });

  it("refuses a reserved letter or one another action has", () => {
    expect(
      findShelfLetterConflict(DEFAULT_SHELF_SHORTCUTS, "favoriteSelected", "E"),
    ).toEqual({ id: "editSelected", kind: "taken" });
    expect(
      findShelfLetterConflict(DEFAULT_SHELF_SHORTCUTS, "favoriteSelected", "C"),
    ).toEqual({ kind: "reserved" });
    expect(
      findShelfLetterConflict(DEFAULT_SHELF_SHORTCUTS, "favoriteSelected", "D"),
    ).toBeNull();
    expect(
      findShelfLetterConflict(DEFAULT_SHELF_SHORTCUTS, "favoriteSelected", "G"),
    ).toBeNull();
  });

  it("shows the user's letters in the cheat sheet and leaves out a cleared action", () => {
    const shortcuts = getClipboardShortcuts("list", remapped);
    const pin = shortcuts.find((shortcut) => {
      return shortcut.id === "pinSelected";
    });

    expect(pin?.keys).toBe("CmdOrCtrl+G");
    expect(
      shortcuts.some((shortcut) => {
        return shortcut.id === "noteSelected";
      }),
    ).toBe(false);
  });
});

describe("helpers", () => {
  it("reads the platform modifier", () => {
    expect(hasCommandModifier({ ctrlKey: false, metaKey: true }, true)).toBe(
      true,
    );
    expect(hasCommandModifier({ ctrlKey: false, metaKey: true }, false)).toBe(
      false,
    );
  });

  it("recognizes every Space spelling", () => {
    expect(isSpaceKey({ code: "", key: "Spacebar" })).toBe(true);
    expect(isSpaceKey({ code: "Space", key: "Unidentified" })).toBe(true);
    expect(isSpaceKey({ code: "KeyA", key: "a" })).toBe(false);
  });
});

describe("shortcut table", () => {
  it("names every bound shortcut in the cheat sheet", () => {
    const ids = new Set(
      CLIPBOARD_SHORTCUTS.map((shortcut) => {
        return shortcut.id;
      }),
    );
    const bound = [
      "closePreviewFilterWindow",
      "undoDelete",
      "pasteSelected",
      "pasteSelectedPlain",
      "previewSelected",
      "deleteSelected",
      "copySelected",
      "openSelected",
      "favoriteSelected",
      "pinSelected",
      "editSelected",
      "noteSelected",
      "navigate",
      "navigateCards",
      "multiSelect",
      "selectAll",
      "jumpToEdge",
      "pageCards",
      "openMenu",
      "pasteAsMenu",
      "toggleRange",
      "switchCategory",
      "switchCustomGroup",
    ];

    for (const id of bound) {
      expect(ids.has(id), id).toBe(true);
    }
  });
});
