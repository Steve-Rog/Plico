import { Select } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { PreferenceSetting, SettingValue } from "../../types/preferences";
import { translatePreferenceOption } from "../../utils/preferenceI18n";
import type { ControlProps } from "./types";

interface SegmentedSelectControlProps extends ControlProps {
  setting: PreferenceSetting;
  value: string;
}

/**
 * Saves short choice settings at once, shown as a Select.
 */
export const SegmentedSelectControl: FC<SegmentedSelectControlProps> = (
  props,
) => {
  const { t } = useTranslation("preferences");
  const { disabled, labelId, onChange, setting, value } = props;

  if (setting.control.type !== "segmented") return null;

  const options = setting.control.options.map((option) => {
    return translatePreferenceOption(t, setting, option);
  });

  const handleChange = async (next: string | number) => {
    await onChange(setting, next);
  };

  return (
    <Select
      aria-labelledby={labelId}
      disabled={disabled}
      onChange={handleChange}
      options={options}
      popupMatchSelectWidth={false}
      value={value}
    />
  );
};

interface SelectControlProps extends ControlProps {
  setting: PreferenceSetting;
  value?: SettingValue;
}

/**
 * Saves long choice or multi-choice settings at once.
 */
export const SelectControl: FC<SelectControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, labelId, onChange, setting, value } = props;

  if (setting.control.type !== "select") return null;

  const options = setting.control.options.map((option) => {
    return translatePreferenceOption(t, setting, option);
  });

  const handleChange = async (next: string | number | string[] | number[]) => {
    await onChange(setting, next as SettingValue);
  };

  return (
    <Select
      aria-labelledby={labelId}
      disabled={disabled}
      mode={setting.control.mode}
      onChange={handleChange}
      options={options}
      popupMatchSelectWidth={false}
      value={value as string | number | string[] | number[]}
    />
  );
};
