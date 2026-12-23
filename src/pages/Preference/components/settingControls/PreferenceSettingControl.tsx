import type { FC } from "react";
import type {
  ChangeStorageLocationResult,
  CleanCacheResult,
  ExportHistoryBackupResult,
  StorageLocation,
} from "@/commands";
import LanguageSwitcher from "@/components/LanguageSwitcher";
import type { Language, Settings } from "@/types/settings";
import type {
  PreferenceSetting,
  PreferenceSettingChangeHandler,
  SettingValue,
} from "../../types/preferences";
import ActionControl from "./ActionControl";
import CaptureOrderControl from "./CaptureOrderControl";
import ClickActionControl from "./ClickActionControl";
import ClipboardGroupSelectControl from "./ClipboardGroupSelectControl";
import DeletionRuleControl from "./DeletionRuleControl";
import NumberControl from "./NumberControl";
import PermissionControl from "./PermissionControl";
import PresetNumberControl from "./PresetNumberControl";
import { SegmentedSelectControl, SelectControl } from "./SelectControls";
import ShelfShortcutKeyControl from "./ShelfShortcutKeyControl";
import ShortcutRecorderControl from "./ShortcutRecorderControl";
import ShortcutTagsControl from "./ShortcutTagsControl";
import StatusControl from "./StatusControl";
import SwitchControl from "./SwitchControl";
import TextareaControl from "./TextareaControl";
import TextControl from "./TextControl";
import ThemeControl from "./ThemeControl";

interface PreferenceSettingControlProps {
  disabled: boolean;
  /** Id of the row title that names the control for screen readers. */
  labelId?: string;
  setting: PreferenceSetting;
  settings: Settings;
  value?: SettingValue;
  storageLocation?: StorageLocation | null;
  onActionComplete?: (
    setting: PreferenceSetting,
    result?:
      | ChangeStorageLocationResult
      | CleanCacheResult
      | ExportHistoryBackupResult,
  ) => void;
  onChange: PreferenceSettingChangeHandler;
}

/**
 * Renders a setting control from the control type the schema declares; shared by Preferences
 * and onboarding.
 */
const PreferenceSettingControl: FC<PreferenceSettingControlProps> = (props) => {
  const {
    disabled,
    labelId,
    setting,
    settings,
    storageLocation,
    value,
    onActionComplete,
    onChange,
  } = props;

  const handleLanguageChange = async (nextLanguage: Language) => {
    await onChange(setting, nextLanguage);
  };

  switch (setting.control.type) {
    case "switch":
      return (
        <SwitchControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={Boolean(value)}
        />
      );
    case "permission":
      return <PermissionControl disabled={disabled} setting={setting} />;
    case "segmented":
      if (setting.id === "appearance.language") {
        return (
          <LanguageSwitcher
            disabled={disabled}
            labelId={labelId}
            onChange={handleLanguageChange}
            value={settings.appearance.language}
          />
        );
      }

      return (
        <SegmentedSelectControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={String(value ?? "")}
        />
      );
    case "select":
      return (
        <SelectControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={value}
        />
      );
    case "clipboardGroupSelect":
      return (
        <ClipboardGroupSelectControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={typeof value === "string" ? value : "preserve"}
        />
      );
    case "sortableTree":
      return (
        <CaptureOrderControl
          disabled={disabled}
          onChange={onChange}
          setting={setting}
          value={value}
        />
      );
    case "number":
      return (
        <NumberControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={typeof value === "number" ? value : 0}
        />
      );
    case "theme":
      return (
        <ThemeControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={settings.appearance.theme}
        />
      );
    case "preset":
      return (
        <PresetNumberControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={value}
        />
      );
    case "clickAction":
      return (
        <ClickActionControl
          disabled={disabled}
          onChange={onChange}
          setting={setting}
          value={settings.clipboard.content.autoPaste}
        />
      );
    case "deletionRule":
      return (
        <DeletionRuleControl
          disabled={disabled}
          onChange={onChange}
          setting={setting}
          settings={settings}
        />
      );
    case "text":
      return (
        <TextControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={typeof value === "string" ? value : ""}
        />
      );
    case "shortcutRecorder":
      return (
        <ShortcutRecorderControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          settings={settings}
          value={typeof value === "string" ? value : ""}
        />
      );
    case "textarea":
    case "appExclusion":
      return (
        <TextareaControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          value={Array.isArray(value) ? value : []}
        />
      );
    case "action":
      return (
        <ActionControl
          disabled={disabled}
          onActionComplete={onActionComplete}
          setting={setting}
          storageLocation={storageLocation ?? null}
        />
      );
    case "status":
      return <StatusControl setting={setting} />;
    case "shelfShortcutKey":
      return (
        <ShelfShortcutKeyControl
          disabled={disabled}
          labelId={labelId}
          onChange={onChange}
          setting={setting}
          settings={settings}
          value={typeof value === "string" ? value : ""}
        />
      );
    case "shortcutTags":
      return <ShortcutTagsControl setting={setting} />;
  }
};

export default PreferenceSettingControl;
