import type { EditableShelfShortcutId } from "@/constants/clipboardShortcuts";
import type { RetentionUnit, Settings } from "@/types/settings";
import type { ShortcutPattern } from "@/utils/shortcut";

export type PreferenceTabId =
  | "general"
  | "shelf"
  | "capture"
  | "privacy"
  | "history"
  | "pinboards"
  | "paste"
  | "shortcuts"
  | "devices"
  | "data";

export interface RetentionSettingValue {
  unit: RetentionUnit;
  value: number;
}

export type SettingValue =
  | boolean
  | number
  | string
  | string[]
  | RetentionSettingValue;

export type PreferenceStorageState = "loading" | "ready" | "error";

export interface PreferenceOption {
  value: string | number;
}

/** A ready-made limit; `amount` 0 means no limit. */
export interface PreferencePreset extends PreferenceOption {
  amount: number;
}

export type PreferenceControl =
  | { type: "switch" }
  | {
      type: "permission";
      kind: "accessibility" | "fullDiskAccess" | "runAsAdministrator";
    }
  | { type: "segmented"; options: PreferenceOption[] }
  | { type: "select"; options: PreferenceOption[]; mode?: "multiple" }
  | { type: "clipboardGroupSelect" }
  | {
      type: "sortableTree";
      options: PreferenceOption[];
    }
  | {
      type: "number";
      max?: number;
      min?: number;
      suffixKey?: string;
    }
  | { type: "theme"; options: PreferenceOption[] }
  | {
      type: "preset";
      options: PreferencePreset[];
      suffixKey: string;
      /** The value is a retention, edited in days. */
      retention?: boolean;
    }
  | { type: "clickAction"; options: PreferenceOption[] }
  | {
      type: "deletionRule";
      options: PreferenceOption[];
      /** The switch that lets this kind of card be deleted at all; none: always deletable. */
      allowSettingId?: string;
    }
  | { type: "text" }
  | { type: "shortcutRecorder" }
  | { type: "textarea" }
  | { type: "appExclusion" }
  | { type: "action"; danger?: boolean }
  | { type: "status" }
  | {
      type: "shelfShortcutKey";
      shortcutId: EditableShelfShortcutId;
      /** Label key in the `clipboard` namespace. */
      labelKey: string;
    }
  | {
      type: "shortcutTags";
      keys: ShortcutPattern;
      /** Label key in the `clipboard` namespace. */
      labelKey: string;
    };

export interface PreferenceSetting {
  control: PreferenceControl;
  disabled?: boolean;
  disabledWhen?: (settings: Settings) => boolean;
  id: string;
  keywords?: string[];
  /** Id of the row that also edits this setting, which then has no row of its own. */
  mergedInto?: string;
  parentId?: string;
  path?: readonly string[];
  status?: "comingSoon" | "alwaysOn" | "requiresBackend" | "experimental";
  value?: (settings: Settings) => SettingValue;
}

export type PreferenceSettingChangeHandler = (
  setting: PreferenceSetting,
  value: SettingValue,
) => Promise<void>;

export interface PreferenceSection {
  /** Technical settings: the group starts closed and opens on a click or a search jump. */
  advanced?: boolean;
  /** Shows the section description under its title. */
  caption?: boolean;
  /** Short rows with no description, two per line. */
  grid?: boolean;
  id: string;
  settings: PreferenceSetting[];
}

export interface PreferenceTab {
  id: PreferenceTabId;
  sections: PreferenceSection[];
}
