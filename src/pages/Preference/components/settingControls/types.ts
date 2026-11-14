import type { PreferenceSettingChangeHandler } from "../../types/preferences";

export interface ControlProps {
  disabled: boolean;
  /** Id of the row title, so the control has an accessible name (`aria-labelledby`). */
  labelId?: string;
  onChange: PreferenceSettingChangeHandler;
}
