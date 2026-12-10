import { beforeEach, describe, expect, it, vi } from "vitest";

type ShortcutModule = typeof import("./shortcut");

/**
 * Loads `./shortcut` with `isMac` forced, since the key labels are resolved at import time.
 */
const loadShortcut = async (isMac: boolean): Promise<ShortcutModule> => {
  vi.resetModules();
  vi.doMock("@/utils/is", () => {
    return { isMac, isWin: !isMac };
  });

  return import("./shortcut");
};

/**
 * A minimal keyboard event: only the fields the shortcut helpers read.
 */
const keyEvent = (
  code: string,
  key: string,
  modifiers: Partial<
    Pick<KeyboardEvent, "altKey" | "ctrlKey" | "metaKey" | "shiftKey">
  > = {},
) => {
  return {
    altKey: false,
    code,
    ctrlKey: false,
    key,
    metaKey: false,
    shiftKey: false,
    ...modifiers,
  } as KeyboardEvent;
};

describe("shortcut helpers on Windows", () => {
  let shortcut: ShortcutModule;

  beforeEach(async () => {
    shortcut = await loadShortcut(false);
  });

  it("shows platform labels for modifiers and named keys", () => {
    expect(shortcut.getShortcutKeyDisplays("CmdOrCtrl+Shift+V")).toEqual([
      "Ctrl",
      "Shift",
      "V",
    ]);
    expect(shortcut.getShortcutKeyDisplay("Escape")).toBe("Esc");
    expect(shortcut.getShortcutKeyDisplay("Meta")).toBe("Win");
    expect(shortcut.getShortcutKeyDisplay("Backspace")).toBe("Backspace");
  });

  it("strips the Key / Digit prefix of key codes and uppercases letters", () => {
    expect(shortcut.getShortcutKeyDisplay("KeyA")).toBe("A");
    expect(shortcut.getShortcutKeyDisplay("Digit7")).toBe("7");
    expect(shortcut.getShortcutKeyDisplay(" q ")).toBe("Q");
    expect(shortcut.getShortcutKeyDisplay("F5")).toBe("F5");
  });

  it("formats a combo with a separator and a recorded combo with plus signs", () => {
    expect(shortcut.formatShortcutDisplay(["Alt", "Shift", "V"])).toBe(
      "Alt + Shift + V",
    );
    expect(shortcut.formatRecordedShortcut("CmdOrCtrl+Shift+V")).toBe(
      "Ctrl+Shift+V",
    );
    expect(shortcut.formatRecordedShortcut("")).toBe("");
  });

  it("normalizes case and spaces for conflict checks", () => {
    expect(shortcut.normalizeShortcutValue(" Alt + Shift +V+ ")).toBe(
      "alt+shift+v",
    );
  });

  it.todo(
    "matches a recorded Control shortcut against a stored CmdOrCtrl shortcut on Windows",
  );

  it("builds a global shortcut only with a modifier or a function key", () => {
    expect(
      shortcut.buildShortcutFromEvent(
        keyEvent("KeyV", "V", { altKey: true, shiftKey: true }),
      ),
    ).toBe("Alt+Shift+V");
    expect(
      shortcut.buildShortcutFromEvent(
        keyEvent("Digit1", "1", { ctrlKey: true, metaKey: true }),
      ),
    ).toBe("Command+Control+1");
    expect(shortcut.buildShortcutFromEvent(keyEvent("KeyV", "v"))).toBeNull();
    expect(shortcut.buildShortcutFromEvent(keyEvent("F5", "F5"))).toBe("F5");
    expect(
      shortcut.buildShortcutFromEvent(
        keyEvent("ShiftLeft", "Shift", { shiftKey: true }),
      ),
    ).toBeNull();
    expect(
      shortcut.buildShortcutFromEvent(keyEvent("IntlBackslash", "§")),
    ).toBeNull();
  });

  it("previews modifiers alone while recording, without repeating the pressed one", () => {
    expect(
      shortcut.buildShortcutPreviewFromEvent(
        keyEvent("ShiftLeft", "Shift", { altKey: true, shiftKey: true }),
      ),
    ).toBe("Alt+Shift");
  });

  it("maps named keys by code", () => {
    expect(shortcut.resolveShortcutEventKey(keyEvent("Space", " "))).toEqual({
      eventKey: "Space",
      shortcutKey: "Space",
    });
    expect(
      shortcut.resolveShortcutEventKey(keyEvent("Escape", "Escape")),
    ).toEqual({ eventKey: "Escape", shortcutKey: "Esc" });
  });

  it("accepts a combo with a modifier or a lone function key", () => {
    expect(shortcut.isRecordableShortcut("Alt+V")).toBe(true);
    expect(shortcut.isRecordableShortcut("F12")).toBe(true);
    expect(shortcut.isRecordableShortcut("V")).toBe(false);
    expect(shortcut.isRecordableShortcut("F13")).toBe(false);
    expect(shortcut.isRecordableShortcut("")).toBe(false);
  });

  it("recognizes modifier event keys", () => {
    expect(shortcut.isShortcutModifierEventKey("Meta")).toBe(true);
    expect(shortcut.isShortcutModifierEventKey("v")).toBe(false);
  });
});

describe("shortcut helpers on macOS", () => {
  let shortcut: ShortcutModule;

  beforeEach(async () => {
    shortcut = await loadShortcut(true);
  });

  it("shows macOS symbols", () => {
    expect(shortcut.getShortcutKeyDisplays("CmdOrCtrl+Shift+V")).toEqual([
      "⌘",
      "⇧",
      "V",
    ]);
    expect(shortcut.getShortcutKeyDisplay("Control")).toBe("⌃");
    expect(shortcut.getShortcutKeyDisplay("Backspace")).toBe("⌫");
  });

  it("joins a recorded combo without separators", () => {
    expect(shortcut.formatRecordedShortcut("Command+Shift+V")).toBe("⌘⇧V");
  });

  it.todo(
    "matches a recorded Command shortcut against a stored CmdOrCtrl shortcut on macOS",
  );
});
