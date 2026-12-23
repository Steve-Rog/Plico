import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/utils/cn";
import type { PreferenceSetting } from "../../types/preferences";
import { translatePreferenceOption } from "../../utils/preferenceI18n";
import type { ControlProps } from "./types";

/** The palettes a choice shows: "auto" is half light, half dark. */
const PREVIEW_PALETTES: Record<string, string[]> = {
  auto: ["light", "dark"],
  dark: ["dark"],
  light: ["light"],
};

const PREVIEW_CARDS = ["first", "second", "third", "fourth"];

interface ThemeControlProps extends ControlProps {
  setting: PreferenceSetting;
  value: string;
}

/**
 * Theme choice as small pictures of the shelf. Real radio buttons underneath, so arrows, focus
 * and screen readers work as usual.
 */
const ThemeControl: FC<ThemeControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, labelId, onChange, setting, value } = props;

  if (setting.control.type !== "theme") return null;

  return (
    <div
      aria-labelledby={labelId}
      className="flex gap-4 py-2"
      role="radiogroup"
    >
      {setting.control.options.map((option) => {
        const theme = String(option.value);
        const { label } = translatePreferenceOption(t, setting, option);
        const checked = theme === value;
        const select = async () => {
          await onChange(setting, theme);
        };

        return (
          <label
            className={cn("flex flex-col items-center gap-1.5 text-xs", {
              "cursor-not-allowed opacity-65": disabled,
              "cursor-pointer": !disabled,
              "text-ant-secondary": !checked,
              "text-ant-text": checked,
            })}
            key={theme}
          >
            <input
              checked={checked}
              className="peer sr-only"
              disabled={disabled}
              name={setting.id}
              onChange={select}
              type="radio"
              value={theme}
            />
            <span
              aria-hidden="true"
              className={cn(
                "relative block h-14 w-24 overflow-hidden rounded-2 peer-focus-visible:outline-2 peer-focus-visible:outline-ant-primary peer-focus-visible:outline-offset-4",
                checked
                  ? "ring-2 ring-ant-primary"
                  : "ring-1 ring-ant-border hover:ring-ant-primary-hover",
              )}
            >
              {PREVIEW_PALETTES[theme]?.map((palette) => {
                return (
                  <span
                    className="theme-preview absolute inset-0 flex items-end gap-1 p-1.5"
                    data-palette={palette}
                    key={palette}
                  >
                    {PREVIEW_CARDS.map((card) => {
                      return (
                        <span
                          className="theme-preview-card h-7 flex-1 rounded-0.75"
                          key={card}
                        />
                      );
                    })}
                  </span>
                );
              })}
            </span>
            {label}
          </label>
        );
      })}
    </div>
  );
};

export default ThemeControl;
