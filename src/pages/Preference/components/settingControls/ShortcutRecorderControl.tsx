import type { FC } from "react";
import { useTranslation } from "react-i18next";
import ShortcutRecorder from "@/components/ShortcutRecorder";
import type { Settings } from "@/types/settings";
import { resolveGlobalShortcutConflicts } from "../../services/globalShortcutConflicts";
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

  const conflicts = resolveGlobalShortcutConflicts(
    t,
    setting.id,
    settings.shortcuts,
  );

  /**
   * After recording, hands the shortcut literal to the common Preferences save flow.
   */
  const handleChange = async (nextValue: string) => {
    await onChange(setting, nextValue);
  };

  return (
    <ShortcutRecorder
      className="-mr-1"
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
