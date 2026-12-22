import { describe, expect, it } from "vitest";
import {
  CLIPBOARD_SHORTCUTS,
  DEFAULT_SHELF_SHORTCUTS,
  findShelfLetterConflict,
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

  it("leaves ⌘ / Ctrl+←/→ to the tab bar, but extends the selection with Shift", () => {
    expect(resolveListKey(key("ArrowLeft", cmd), mac)).toBeNull();
    expect(resolveListKey(key("ArrowRight", cmd), mac)).toBeNull();
    expect(resolveListKey(key("ArrowRight", ctrl), win)).toBeNull();
    expect(
      resolveListKey(key("ArrowRight", { ...cmd, shiftKey: true }), mac),
    ).toEqual({ direction: 1, id: "navigate" });
    expect(
      resolveListKey(key("ArrowLeft", { ...ctrl, shiftKey: true }), win),
    ).toEqual({ direction: -1, id: "navigate" });
    // Ctrl on macOS and ⌘ on Windows are not the command modifier: plain moves.
    expect(resolveListKey(key("ArrowRight", ctrl), mac)).toEqual({
      direction: 1,
      id: "navigate",
    });
    expect(resolveListKey(key("ArrowDown", cmd), mac)).toEqual({
      direction: 1,
      id: "navigate",
    });
  });

  it("uses Ctrl on Windows and ignores ⌘ there", () => {
    expect(resolveListKey(key("d", ctrl), win)).toEqual({
      id: "favoriteSelected",
    });
    expect(resolveListKey(key("d", cmd), win)).toBeNull();
    expect(resolveListKey(key("d", ctrl), mac)).toBeNull();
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

  it("turns the card with Alt+Enter or Alt+arrows only", () => {
    for (const context of [mac, win]) {
      expect(resolveListKey(key("Enter", { altKey: true }), context)).toEqual({
        direction: 1,
        id: "pasteAsMenu",
        isArrow: false,
      });
      expect(
        resolveListKey(key("ArrowLeft", { altKey: true }), context),
      ).toEqual({ direction: -1, id: "pasteAsMenu", isArrow: true });
      expect(resolveListKey(key("ArrowUp", { altKey: true }), context)).toEqual(
        { direction: -1, id: "navigate" },
      );
    }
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
    caretInSearch: false,
    ignoredTarget: false,
    isMac: true,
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

  it("switches the view with Tab / Shift+Tab", () => {
    expect(resolveGroupKey(key("Tab"), shelf)).toEqual({
      direction: 1,
      id: "switchView",
    });
    expect(resolveGroupKey(key("Tab", { shiftKey: true }), shelf)).toEqual({
      direction: -1,
      id: "switchView",
    });
  });

  it("switches the view with ⌘←/→ on macOS and Ctrl+←/→ on Windows", () => {
    const windows = { ...shelf, isMac: false };

    expect(resolveGroupKey(key("ArrowLeft", cmd), shelf)).toEqual({
      direction: -1,
      id: "switchView",
    });
    expect(resolveGroupKey(key("ArrowRight", cmd), shelf)).toEqual({
      direction: 1,
      id: "switchView",
    });
    expect(resolveGroupKey(key("ArrowLeft", ctrl), windows)).toEqual({
      direction: -1,
      id: "switchView",
    });
    expect(resolveGroupKey(key("ArrowRight", ctrl), windows)).toEqual({
      direction: 1,
      id: "switchView",
    });
    expect(resolveGroupKey(key("ArrowRight", ctrl), shelf)).toBeNull();
    expect(resolveGroupKey(key("ArrowRight", cmd), windows)).toBeNull();
  });

  it("leaves plain and Shift arrows, and ⌘↑/↓, to the cards", () => {
    expect(resolveGroupKey(key("ArrowLeft"), shelf)).toBeNull();
    expect(resolveGroupKey(key("ArrowRight"), shelf)).toBeNull();
    expect(
      resolveGroupKey(key("ArrowRight", { ...cmd, shiftKey: true }), shelf),
    ).toBeNull();
    expect(
      resolveGroupKey(key("ArrowLeft", { ...ctrl, shiftKey: true }), {
        ...shelf,
        isMac: false,
      }),
    ).toBeNull();
    expect(resolveGroupKey(key("ArrowDown", cmd), shelf)).toBeNull();
  });

  it("leaves ⌘←/→ to the search caret on macOS only", () => {
    const typed = { ...shelf, caretInSearch: true };

    expect(resolveGroupKey(key("ArrowLeft", cmd), typed)).toBeNull();
    expect(resolveGroupKey(key("Tab"), typed)).toEqual({
      direction: 1,
      id: "switchView",
    });
    expect(
      resolveGroupKey(key("ArrowRight", ctrl), { ...typed, isMac: false }),
    ).toEqual({ direction: 1, id: "switchView" });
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
      caretInSearch: false,
      ignoredTarget: false,
      isMac: true,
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
  it("lists every bound shortcut", () => {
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
      "navigateCards",
      "multiSelect",
      "selectAll",
      "jumpToEdge",
      "pageCards",
      "openMenu",
      "pasteAsMenu",
      "turnCard",
      "toggleOverview",
      "toggleRange",
      "switchView",
    ];

    for (const id of bound) {
      expect(ids.has(id), id).toBe(true);
    }
  });
});
