import { type FC, useId } from "react";
import { useTranslation } from "react-i18next";
import PreferenceSettingControl from "@/pages/Preference/components/settingControls/PreferenceSettingControl";
import { resolveSettingVisual } from "@/pages/Preference/components/settingControls/settingVisual";
import type {
  PreferenceSetting,
  PreferenceSettingChangeHandler,
} from "@/pages/Preference/types/preferences";
import { translatePreferenceSetting } from "@/pages/Preference/utils/preferenceI18n";
import type { Settings } from "@/types/settings";
import OnboardingCard from "./OnboardingCard";

interface OnboardingPreferenceCardProps {
  compact?: boolean;
  setting: PreferenceSetting;
  settings: Settings;
  onChange: PreferenceSettingChangeHandler;
}

/**
 * Reuses a preference setting's text, icon and control inside the onboarding card style.
 */
const OnboardingPreferenceCard: FC<OnboardingPreferenceCardProps> = (props) => {
  const { compact = false, setting, settings, onChange } = props;
  const { t } = useTranslation("preferences");
  const value = setting.value?.(settings);
  const disabled =
    setting.disabled === true || setting.disabledWhen?.(settings) === true;
  const visual = resolveSettingVisual(setting.id);
  const titleId = useId();

  return (
    <OnboardingCard
      compact={compact}
      description={translatePreferenceSetting(t, setting, "description")}
      icon={visual.icon}
      title={translatePreferenceSetting(t, setting, "title")}
      titleId={titleId}
    >
      <PreferenceSettingControl
        disabled={disabled}
        labelId={titleId}
        onChange={onChange}
        setting={setting}
        settings={settings}
        value={value}
      />
    </OnboardingCard>
  );
};

export default OnboardingPreferenceCard;
