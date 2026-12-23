import { Segmented } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { Settings } from "@/types/settings";
import { findPreferenceSetting } from "../../config/preferenceSchema";
import type { PreferenceSetting } from "../../types/preferences";
import { translatePreferenceOption } from "../../utils/preferenceI18n";
import type { ControlProps } from "./types";

type DeletionRule = "never" | "ask" | "direct";

interface DeletionRuleControlProps extends ControlProps {
  setting: PreferenceSetting;
  settings: Settings;
}

/**
 * What deleting one kind of card does: not possible, after a confirmation, or at once. It writes
 * the confirmation setting of its row and, where cards can be protected, the "allow" one.
 */
const DeletionRuleControl: FC<DeletionRuleControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, onChange, setting, settings } = props;

  if (setting.control.type !== "deletionRule") return null;

  const { allowSettingId, options } = setting.control;
  const allowSetting = allowSettingId
    ? findPreferenceSetting(allowSettingId)
    : null;
  const allowed = allowSetting?.value?.(settings) !== false;
  const asks = setting.value?.(settings) === true;
  const rule: DeletionRule = !allowed ? "never" : asks ? "ask" : "direct";

  /** The confirmation is saved first: cards never become deletable with the old answer. */
  const changeRule = async (next: DeletionRule) => {
    if (next !== "never") await onChange(setting, next === "ask");
    if (allowSetting) await onChange(allowSetting, next !== "never");
  };

  return (
    <Segmented<DeletionRule>
      aria-label={t(`schema.settings.${setting.id}.title`)}
      disabled={disabled}
      onChange={changeRule}
      options={options.map((option) => {
        return {
          label: translatePreferenceOption(t, setting, option).label,
          value: option.value as DeletionRule,
        };
      })}
      value={rule}
    />
  );
};

export default DeletionRuleControl;
