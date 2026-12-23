import { Segmented } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { AutoPaste } from "@/types/settings";
import type { PreferenceSetting } from "../../types/preferences";
import {
  type ClickAction,
  type ClickGesture,
  joinClickAction,
  splitClickAction,
} from "../../utils/settingChoices";
import type { ControlProps } from "./types";

const GESTURES: ClickGesture[] = ["single", "double"];
const ACTIONS: ClickAction[] = ["paste", "copy", "nothing"];

interface ClickActionControlProps extends ControlProps {
  setting: PreferenceSetting;
  value: AutoPaste;
}

/** Left-click behavior as two short choices: which click, and what it does to the card. */
const ClickActionControl: FC<ClickActionControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, onChange, setting, value } = props;
  const { action, gesture } = splitClickAction(value);

  const changeGesture = async (next: ClickGesture) => {
    await onChange(setting, joinClickAction(next, action));
  };

  const changeAction = async (next: ClickAction) => {
    await onChange(setting, joinClickAction(gesture, next));
  };

  return (
    <div className="flex items-center gap-2">
      {action === "nothing" ? null : (
        <Segmented<ClickGesture>
          aria-label={t("clickAction.gesture")}
          disabled={disabled}
          onChange={changeGesture}
          options={GESTURES.map((option) => {
            return {
              label: t(`clickAction.gestures.${option}`),
              value: option,
            };
          })}
          value={gesture}
        />
      )}
      <Segmented<ClickAction>
        aria-label={t("clickAction.action")}
        disabled={disabled}
        onChange={changeAction}
        options={ACTIONS.map((option) => {
          return { label: t(`clickAction.actions.${option}`), value: option };
        })}
        value={action}
      />
    </div>
  );
};

export default ClickActionControl;
