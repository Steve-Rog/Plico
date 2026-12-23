import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { InputNumber, Select, Space } from "antd";
import { type FC, type FocusEvent, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { setWindowDirty } from "@/commands";
import type { Retention } from "@/types/settings";
import type { PreferenceSetting, SettingValue } from "../../types/preferences";
import {
  translatePreferenceNumberSuffix,
  translatePreferenceOption,
} from "../../utils/preferenceI18n";
import {
  daysToRetention,
  findPreset,
  retentionToDays,
} from "../../utils/settingChoices";
import type { ControlProps } from "./types";

const CUSTOM = "custom";
/** Far above any real limit, and safe for the numbers and dates Rust computes from it. */
const MAX_AMOUNT = 1_000_000;

interface PresetNumberControlProps extends ControlProps {
  setting: PreferenceSetting;
  value?: SettingValue;
}

/**
 * A limit picked from ready-made choices, "no limit" included, with a field for any other number.
 * Choosing "custom" saves nothing until a number is typed: a half-made choice must not shorten
 * the history.
 */
const PresetNumberControl: FC<PresetNumberControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, labelId, onChange, setting, value } = props;
  const control = setting.control.type === "preset" ? setting.control : null;
  const amount = resolveAmount(value);
  const [customOpen, setCustomOpen] = useState(false);
  const [draft, setDraft] = useState<number | null>(amount || null);
  const dirtyRef = useRef(false);
  const windowLabelRef = useRef(getCurrentWebviewWindow().label);
  const dirtyOwner = `number:${setting.id}`;
  const preset = control ? findPreset(control.options, amount) : void 0;
  const custom = customOpen || !preset;
  const dirty = custom && draft !== null && draft !== amount;

  useEffect(() => {
    setDraft(amount || null);
    setCustomOpen(false);
  }, [amount]);

  useEffect(() => {
    if (dirtyRef.current === dirty) return;

    dirtyRef.current = dirty;
    void setWindowDirty(windowLabelRef.current, dirtyOwner, dirty);
  }, [dirty, dirtyOwner]);

  useEffect(() => {
    return () => {
      if (!dirtyRef.current) return;

      dirtyRef.current = false;
      void setWindowDirty(windowLabelRef.current, dirtyOwner, false);
    };
  }, [dirtyOwner]);

  if (!control) return null;

  const options = [...control.options, { value: CUSTOM }].map((option) => {
    return {
      label: translatePreferenceOption(t, setting, option).label,
      value: option.value,
    };
  });

  const save = async (next: number) => {
    await onChange(setting, control.retention ? daysToRetention(next) : next);
  };

  const selectOption = async (next: string | number) => {
    if (next === CUSTOM) {
      setCustomOpen(true);
      return;
    }

    const picked = control.options.find((option) => {
      return option.value === next;
    });
    if (!picked) return;

    setCustomOpen(false);
    await save(picked.amount);
  };

  /** An empty or unchanged field goes back to the saved choice and saves nothing. */
  const commitDraft = async () => {
    if (!dirty || draft === null) {
      setDraft(amount || null);
      setCustomOpen(false);
      return;
    }

    await save(draft);
  };

  /** Typing replaces the shown number instead of adding digits to it. */
  const selectNumber = (event: FocusEvent<HTMLInputElement>) => {
    event.currentTarget.select();
  };

  return (
    <div className="flex items-center gap-2">
      {custom ? (
        <Space.Compact>
          <InputNumber
            aria-labelledby={labelId}
            autoFocus={customOpen}
            className="w-24"
            disabled={disabled}
            max={MAX_AMOUNT}
            min={1}
            onBlur={commitDraft}
            onChange={setDraft}
            onFocus={selectNumber}
            onPressEnter={commitDraft}
            precision={0}
            value={draft}
          />
          <Space.Addon>
            {translatePreferenceNumberSuffix(t, setting)}
          </Space.Addon>
        </Space.Compact>
      ) : null}
      <Select
        aria-labelledby={labelId}
        disabled={disabled}
        listHeight={320}
        onChange={selectOption}
        options={options}
        popupMatchSelectWidth={false}
        value={custom ? CUSTOM : preset?.value}
      />
    </div>
  );
};

export default PresetNumberControl;

/** The number behind a saved limit: retentions become days, anything unknown means no limit. */
function resolveAmount(value?: SettingValue) {
  if (typeof value === "number") return value;
  if (typeof value === "object" && !Array.isArray(value)) {
    return retentionToDays(value satisfies Retention);
  }

  return 0;
}
