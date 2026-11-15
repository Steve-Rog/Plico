import type { TFunction } from "i18next";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import ShortcutRecorder, {
  type ShortcutRecorderConflict,
} from "@/components/ShortcutRecorder";
import type { Settings } from "@/types/settings";
import type { PreferenceSetting } from "../../types/preferences";
import { translatePreferencePlaceholder } from "../../utils/preferenceI18n";
import type { ControlProps } from "./types";

interface ShortcutRecorderControlProps extends ControlProps {
  setting: PreferenceSetting;
  settings: Settings;
  value: string;
}

/**
 * Global shortcut recorder in Preferences: reuses ShortcutRecorder and saves the setting when
 * recording ends.
 */
const ShortcutRecorderControl: FC<ShortcutRecorderControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, labelId, onChange, setting, settings, value } = props;

  if (setting.control.type !== "shortcutRecorder") return null;

  const conflicts = resolveGlobalShortcutConflicts(t, setting, settings);

  /**
   * After recording, hands the shortcut literal to the common Preferences save flow.
   */
  const handleChange = async (nextValue: string) => {
    await onChange(setting, nextValue);
  };

  return (
    <ShortcutRecorder
      conflicts={conflicts}
      disabled={disabled}
      labelId={labelId}
      onChange={handleChange}
      placeholder={translatePreferencePlaceholder(t, setting)}
      value={value}
    />
  );
};

export default ShortcutRecorderControl;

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
function globalShortcutValue(settings: Settings, id: GlobalShortcutId) {
  switch (id) {
    case "shortcuts.openClipboard":
      return settings.shortcuts.openClipboard;
    case "shortcuts.openPreference":
      return settings.shortcuts.openPreference;
    case "shortcuts.pasteStack":
      return settings.shortcuts.pasteStack;
    case "shortcuts.pasteStackNext":
      return settings.shortcuts.pasteStackNext;
  }
}

/**
 * The global shortcuts in Preferences must differ, so one combo never triggers two actions.
 */
function resolveGlobalShortcutConflicts(
  t: TFunction<"preferences">,
  setting: PreferenceSetting,
  settings: Settings,
): ShortcutRecorderConflict[] {
  const isGlobal = GLOBAL_SHORTCUT_IDS.some((id) => {
    return id === setting.id;
  });

  if (!isGlobal) return [];

  const others = GLOBAL_SHORTCUT_IDS.filter((id) => {
    return id !== setting.id;
  }).map((id) => {
    return {
      label: translateShortcutSettingTitle(t, id),
      value: globalShortcutValue(settings, id),
    };
  });

  if (!PASTE_STACK_SHORTCUT_IDS.includes(setting.id)) return others;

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
