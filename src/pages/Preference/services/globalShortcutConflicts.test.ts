import { createInstance } from "i18next";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { Shortcuts } from "@/types/settings";
import { findShortcutConflict } from "@/utils/shortcut";
import { resolveGlobalShortcutConflicts } from "./globalShortcutConflicts";

vi.mock("@/utils/is", () => {
  return { isMac: false };
});

const i18n = createInstance();
const t = i18n.getFixedT("en", "preferences");
const SHORTCUTS: Shortcuts = {
  openClipboard: "Alt+V",
  openPreference: "Alt+,",
  pasteStack: "Alt+Shift+V",
  pasteStackNext: "Alt+Shift+N",
  shelf: {
    createGroup: "N",
    editSelected: "E",
    favoriteSelected: "F",
    noteSelected: "M",
    openSelected: "O",
    pinSelected: "P",
    pinWindow: "H",
    toggleRange: "R",
  },
  winV: false,
};

beforeAll(async () => {
  await i18n.init({ lng: "en", resources: {} });
});

describe("Preferences shortcut conflicts", () => {
  it("finds another action with the same shortcut and excludes the edited action", () => {
    const conflicts = resolveGlobalShortcutConflicts(
      t,
      "shortcuts.openClipboard",
      SHORTCUTS,
    );

    expect(findShortcutConflict(" alt + shift + v ", conflicts)?.value).toBe(
      "Alt+Shift+V",
    );
    expect(findShortcutConflict("Alt+V", conflicts)).toBeNull();
    expect(findShortcutConflict("", conflicts)).toBeNull();
    expect(findShortcutConflict("Alt+X", conflicts)).toBeNull();
  });

  it.each([
    "Command+C",
    "Control+V",
    "Shift+Insert",
    "Control+Insert",
    "Shift+Delete",
  ])("reserves %s for the system on both Paste Stack settings", (combo) => {
    for (const id of ["shortcuts.pasteStack", "shortcuts.pasteStackNext"]) {
      const conflicts = resolveGlobalShortcutConflicts(t, id, SHORTCUTS);

      expect(findShortcutConflict(combo, conflicts)).toEqual({
        label: "systemEditShortcut",
        value: combo,
      });
    }
  });

  it("only adds the reserved edit keys to Paste Stack actions", () => {
    const conflicts = resolveGlobalShortcutConflicts(
      t,
      "shortcuts.openPreference",
      SHORTCUTS,
    );

    expect(findShortcutConflict("Control+V", conflicts)).toBeNull();
    expect(resolveGlobalShortcutConflicts(t, "display", SHORTCUTS)).toEqual([]);
  });
});
