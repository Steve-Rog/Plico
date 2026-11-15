import { getClipboardShortcuts } from "@/constants/clipboardShortcuts";
import type { Settings } from "@/types/settings";
import { isWin } from "@/utils/is";
import type { PreferenceSetting, PreferenceTab } from "../../types/preferences";

/**
 * Read-only rows for the keys bound inside the shelf; the table is shared with the cheat sheet.
 */
const SHELF_SHORTCUT_SETTINGS: PreferenceSetting[] = getClipboardShortcuts(
  "shelf",
).map((shortcut) => {
  return {
    control: {
      keys: shortcut.keys,
      labelKey: `shortcuts.${shortcut.id}`,
      type: "shortcutTags",
    },
    id: `shelfShortcuts.${shortcut.id}`,
    keywords: ["shortcut", "keyboard", "shelf"],
  };
});

/** Preferences tab "shortcuts". */
export const shortcutsTab: PreferenceTab = {
  icon: "i-lucide:keyboard",
  id: "shortcuts",
  sections: [
    {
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
    {
      id: "shelfShortcuts",
      settings: SHELF_SHORTCUT_SETTINGS,
    },
  ],
};
