import { InputNumber, Space } from "antd";
import type { FC } from "react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { RetentionUnit } from "@/types/settings";
import type {
  PreferenceSetting,
  RetentionSettingValue,
  SettingValue,
} from "../../types/preferences";
import type { ControlProps } from "./types";

const DEFAULT_RETENTION_UNIT: RetentionUnit = "days";

interface RetentionControlProps extends ControlProps {
  setting: PreferenceSetting;
  value: RetentionSettingValue;
}

/**
 * Normalizes an unknown value to a retention object, so an empty snapshot or a schema mistake
 * cannot crash the control.
 */
export function resolveRetentionValue(
  value?: SettingValue,
): RetentionSettingValue {
  if (
    typeof value === "object" &&
    value !== null &&
    !Array.isArray(value) &&
    "unit" in value &&
    "value" in value
  ) {
    return value;
  }

  return { unit: DEFAULT_RETENTION_UNIT, value: 0 };
}

/**
 * History retention control: the unit is days, 0 means no cleanup by age.
 */
const RetentionControl: FC<RetentionControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, labelId, onChange, setting, value } = props;
  const [draftValue, setDraftValue] = useState<number | null>(value.value);

  useEffect(() => {
    setDraftValue(value.value);
  }, [value]);

  const commit = async (nextValue: number | null) => {
    const normalizedValue = Math.max(0, nextValue ?? 0);
    const next: RetentionSettingValue = {
      unit: DEFAULT_RETENTION_UNIT,
      value: normalizedValue,
    };

    setDraftValue(normalizedValue);
    await onChange(setting, next);
  };

  const handleValueChange = (next: number | null) => {
    setDraftValue(next);
  };

  const handleBlur = async () => {
    await commit(draftValue);
  };

  const handlePressEnter = async () => {
    await commit(draftValue);
  };

  return (
    <Space.Compact>
      <InputNumber
        aria-labelledby={labelId}
        disabled={disabled}
        min={0}
        onBlur={handleBlur}
        onChange={handleValueChange}
        onPressEnter={handlePressEnter}
        value={draftValue}
      />
      <Space.Addon>{t("schema.retentionUnits.days")}</Space.Addon>
    </Space.Compact>
  );
};

export default RetentionControl;
