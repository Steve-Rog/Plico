import type { TFunction } from "i18next";
import type { Shortcuts } from "@/types/settings";
import type { ShortcutRecorderConflict } from "@/utils/shortcut";

/** The global shortcuts recorded in Preferences, with their settings ids. */
const GLOBAL_SHORTCUT_IDS = [
  "shortcuts.openClipboard",
  "shortcuts.openPreference",
  "shortcuts.pasteStack",
  "shortcuts.pasteStackNext",
] as const;

type GlobalShortcutId = (typeof GLOBAL_SHORTCUT_IDS)[number];

const PASTE_STACK_SHORTCUT_IDS: readonly string[] = [
  "shortcuts.pasteStack",
  "shortcuts.pasteStackNext",
];

/** The system cut / copy / paste keys as the recorder writes them. */
const SYSTEM_EDIT_SHORTCUTS = [
  "Command+C",
  "Command+V",
  "Command+X",
  "Control+C",
  "Control+V",
  "Control+X",
  "Shift+Insert",
  "Control+Insert",
  "Shift+Delete",
];

/**
 * The current value of a global shortcut setting.
 */
function globalShortcutValue(shortcuts: Shortcuts, id: GlobalShortcutId) {
  switch (id) {
    case "shortcuts.openClipboard":
      return shortcuts.openClipboard;
    case "shortcuts.openPreference":
      return shortcuts.openPreference;
    case "shortcuts.pasteStack":
      return shortcuts.pasteStack;
    case "shortcuts.pasteStackNext":
      return shortcuts.pasteStackNext;
  }
}

/**
 * The global shortcuts in Preferences must differ, so one combo never triggers two actions.
 */
export function resolveGlobalShortcutConflicts(
  t: TFunction<"preferences">,
  settingId: string,
  shortcuts: Shortcuts,
): ShortcutRecorderConflict[] {
  const isGlobal = GLOBAL_SHORTCUT_IDS.some((id) => {
    return id === settingId;
  });

  if (!isGlobal) return [];

  const others = GLOBAL_SHORTCUT_IDS.filter((id) => {
    return id !== settingId;
  }).map((id) => {
    return {
      label: translateShortcutSettingTitle(t, id),
      value: globalShortcutValue(shortcuts, id),
    };
  });

  if (!PASTE_STACK_SHORTCUT_IDS.includes(settingId)) return others;

  // A Paste Stack shortcut on the system keys would swallow them while a stack runs (Rust refuses
  // them too, see `SYSTEM_EDIT_SHORTCUTS`).
  const systemLabel = t("systemEditShortcut");
  const system = SYSTEM_EDIT_SHORTCUTS.map((value) => {
    return { label: systemLabel, value };
  });

  return [...others, ...system];
}

/**
 * The shortcut setting title by its stable id, named in the conflict toast as the one using it.
 */
function translateShortcutSettingTitle(
  t: TFunction<"preferences">,
  id: string,
) {
  return t(`schema.settings.${id}.title`);
}
