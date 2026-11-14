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

/**
 * The two global shortcuts in Preferences must differ, so one combo never triggers two actions.
 */
function resolveGlobalShortcutConflicts(
  t: TFunction<"preferences">,
  setting: PreferenceSetting,
  settings: Settings,
) {
  const openClipboardConflict = {
    label: translateShortcutSettingTitle(t, "shortcuts.openClipboard"),
    value: settings.shortcuts.openClipboard,
  };
  const openPreferenceConflict = {
    label: translateShortcutSettingTitle(t, "shortcuts.openPreference"),
    value: settings.shortcuts.openPreference,
  };

  switch (setting.id) {
    case "shortcuts.openClipboard":
      return [openPreferenceConflict];
    case "shortcuts.openPreference":
      return [openClipboardConflict];
    default:
      return [] satisfies ShortcutRecorderConflict[];
  }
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
