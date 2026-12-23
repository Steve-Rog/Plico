import {
  CLIPBOARD_SHORTCUTS,
  isEditableShelfShortcutId,
} from "@/constants/clipboardShortcuts";
import type { Settings } from "@/types/settings";
import { isWin } from "@/utils/is";
import type {
  PreferenceSection,
  PreferenceSetting,
  PreferenceTab,
} from "../../types/preferences";

/** What each group of shelf keys is for, in Preferences order. */
const SHELF_SHORTCUT_GROUPS = {
  shelfShortcutsItem: [
    "copySelected",
    "openSelected",
    "editSelected",
    "noteSelected",
    "favoriteSelected",
    "pinSelected",
    "deleteSelected",
    "undoDelete",
    "openMenu",
    "turnCard",
  ],
  shelfShortcutsMove: [
    "navigateCards",
    "pageCards",
    "jumpToEdge",
    "switchView",
    "toggleRange",
    "focusSearch",
    "multiSelect",
    "selectAll",
  ],
  shelfShortcutsPaste: [
    "pasteSelected",
    "pasteSelectedPlain",
    "pasteAsMenu",
    "pasteNth",
  ],
  shelfShortcutsWindow: [
    "previewSelected",
    "toggleOverview",
    "createGroup",
    "pinWindow",
    "openPreference",
    "closePreviewFilterWindow",
  ],
} as const;

/**
 * Rows for the keys bound inside the shelf: a key field for the editable ⌘ / Ctrl actions,
 * read-only badges for the fixed keys.
 */
const SHELF_SHORTCUT_SETTINGS: PreferenceSetting[] = CLIPBOARD_SHORTCUTS.map(
  (shortcut): PreferenceSetting => {
    const id = `shelfShortcuts.${shortcut.id}`;
    const labelKey = `shortcuts.${shortcut.id}`;
    const keywords = ["shortcut", "keyboard", "shelf"];

    if (!isEditableShelfShortcutId(shortcut.id)) {
      return {
        control: { keys: shortcut.keys, labelKey, type: "shortcutTags" },
        id,
        keywords,
      };
    }

    const shortcutId = shortcut.id;

    return {
      control: { labelKey, shortcutId, type: "shelfShortcutKey" },
      id,
      keywords,
      path: ["shortcuts", "shelf", shortcutId],
      value: (settings) => {
        return settings.shortcuts.shelf[shortcutId];
      },
    };
  },
);

/**
 * The section of one group. An id missing from `CLIPBOARD_SHORTCUTS` throws at startup; one
 * missing from the groups fails the schema test, which lists every setting.
 */
function shelfShortcutSection(
  id: keyof typeof SHELF_SHORTCUT_GROUPS,
): PreferenceSection {
  return {
    grid: true,
    id,
    settings: SHELF_SHORTCUT_GROUPS[id].map((shortcutId) => {
      const setting = SHELF_SHORTCUT_SETTINGS.find((item) => {
        return item.id === `shelfShortcuts.${shortcutId}`;
      });
      if (!setting) throw new Error(`unknown shelf shortcut: ${shortcutId}`);

      return setting;
    }),
  };
}

/** Preferences tab "shortcuts". */
export const shortcutsTab: PreferenceTab = {
  id: "shortcuts",
  sections: [
    {
      caption: true,
      id: "globalShortcuts",
      settings: [
        {
          control: { type: "shortcutRecorder" },
          id: "shortcuts.openClipboard",
          keywords: ["shortcut", "hotkey", "open"],
          path: ["shortcuts", "openClipboard"],
          value: (settings) => {
            return settings.shortcuts.openClipboard;
          },
        },
        {
          control: { type: "shortcutRecorder" },
          id: "shortcuts.openPreference",
          keywords: ["shortcut", "hotkey", "preference"],
          path: ["shortcuts", "openPreference"],
          value: (settings) => {
            return settings.shortcuts.openPreference;
          },
        },
        {
          control: { type: "shortcutRecorder" },
          id: "shortcuts.pasteStack",
          keywords: ["shortcut", "hotkey", "paste stack", "queue", "sequence"],
          path: ["shortcuts", "pasteStack"],
          value: (settings) => {
            return settings.shortcuts.pasteStack;
          },
        },
        {
          control: { type: "shortcutRecorder" },
          id: "shortcuts.pasteStackNext",
          keywords: ["shortcut", "hotkey", "paste stack", "next", "sequence"],
          path: ["shortcuts", "pasteStackNext"],
          value: (settings) => {
            return settings.shortcuts.pasteStackNext;
          },
        },
        ...(isWin
          ? [
              {
                control: { type: "switch" } as const,
                id: "shortcuts.winV",
                keywords: [
                  "win",
                  "winv",
                  "windows",
                  "clipboard history",
                  "super",
                ],
                path: ["shortcuts", "winV"] as const,
                value: (settings: Settings) => {
                  return settings.shortcuts.winV;
                },
              },
            ]
          : []),
      ],
    },
    shelfShortcutSection("shelfShortcutsPaste"),
    shelfShortcutSection("shelfShortcutsMove"),
    shelfShortcutSection("shelfShortcutsItem"),
    shelfShortcutSection("shelfShortcutsWindow"),
  ],
};
