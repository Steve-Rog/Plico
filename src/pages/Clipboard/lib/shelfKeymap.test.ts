import { describe, expect, it } from "vitest";
import { CLIPBOARD_SHORTCUTS } from "@/constants/clipboardShortcuts";
import {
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
    Pick<KeyboardEvent, "code" | "ctrlKey" | "metaKey" | "shiftKey">
  > = {},
) => {
  return {
    code: "",
    ctrlKey: false,
    key: value,
    metaKey: false,
    shiftKey: false,
    ...modifiers,
  };
};

const mac: ListKeyContext = {
  hasItems: true,
  isMac: true,
  isShelf: true,
  nativeCopy: false,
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
    isShelf: true,
  };

  it("toggles the range with either modifier", () => {
    expect(resolveGroupKey(key("q", cmd), shelf)).toEqual({
      id: "toggleRange",
    });
    expect(resolveGroupKey(key("Q", ctrl), shelf)).toEqual({
      id: "toggleRange",
    });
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
      "toggleRange",
      "switchCategory",
      "switchCustomGroup",
    ];

    for (const id of bound) {
      expect(ids.has(id), id).toBe(true);
    }
  });
});
