import type { TFunction } from "i18next";
import { motion } from "motion/react";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type {
  ChangeStorageLocationResult,
  CleanCacheResult,
  ExportHistoryBackupResult,
  StorageLocation,
} from "@/commands";
import type { Settings } from "@/types/settings";
import { cn } from "@/utils/cn";
import { INSTANT, motionTransition } from "@/utils/motion";
import type {
  PreferenceSetting,
  PreferenceSettingChangeHandler,
} from "../types/preferences";
import { translatePreferenceSetting } from "../utils/preferenceI18n";
import PreferenceStatusBadge from "./PreferenceStatusBadge";
import PreferenceSettingControl from "./settingControls/PreferenceSettingControl";

interface PreferenceSettingRowProps {
  /** A cell of a two-column section: no line below, and a long title wraps. */
  cell?: boolean;
  highlighted: boolean;
  highlightToken: number;
  setting: PreferenceSetting;
  settings: Settings;
  shouldReduceMotion: boolean;
  storageLocation: StorageLocation | null;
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
 * One setting row: the explanation on the left, its control on the right.
 */
const PreferenceSettingRow: FC<PreferenceSettingRowProps> = (props) => {
  const { t } = useTranslation("preferences");
  const {
    cell = false,
    highlighted,
    highlightToken,
    setting,
    settings,
    shouldReduceMotion,
    storageLocation,
    onActionComplete,
    onChange,
  } = props;
  const value = setting.value?.(settings);
  const parentDisabled = setting.disabledWhen?.(settings) === true;
  const disabled = setting.disabled === true || parentDisabled;
  const childSetting = setting.parentId !== void 0;
  const collapsed = childSetting && parentDisabled;
  const labelId = `preference-setting-${setting.id}`;
  const description = resolveSettingDescription(t, setting, storageLocation);
  // A title-only row is a 44 px line, like a macOS settings row; a caption makes it taller.
  const rowMinHeight = description ? "3.875rem" : "2.75rem";
  const rowPadding = description ? "0.6875rem" : "0.375rem";
  const highlightOpacity = shouldReduceMotion
    ? 0.08
    : [0, 0.1, 0.055, 0.085, 0.045, 0.07, 0.025, 0];
  const rowTransition = shouldReduceMotion
    ? INSTANT
    : motionTransition("enter", "out");

  return (
    <motion.div
      animate={{
        borderBottomWidth: collapsed || cell ? 0 : 1,
        height: collapsed ? 0 : "auto",
        minHeight: collapsed ? 0 : rowMinHeight,
        opacity: collapsed ? 0 : 1,
        paddingBottom: collapsed ? 0 : rowPadding,
        paddingTop: collapsed ? 0 : rowPadding,
      }}
      className={cn(
        "group relative flex items-center overflow-hidden border-ant-split border-b px-4 transition-colors last:border-b-transparent motion-reduce:transition-none",
        {
          "gap-3": cell,
          "gap-5 hover:bg-ant-fill-quaternary": !cell,
          "pl-12": childSetting,
          "pointer-events-none": collapsed,
        },
      )}
      data-preference-setting-id={setting.id}
      initial={false}
      transition={rowTransition}
    >
      {highlighted ? (
        <motion.span
          animate={{ opacity: highlightOpacity }}
          className="pointer-events-none absolute inset-0 bg-ant-primary"
          initial={{ opacity: 0 }}
          key={highlightToken}
          transition={{
            duration: shouldReduceMotion ? 0 : 2.35,
            ease: "easeInOut",
            times: shouldReduceMotion
              ? void 0
              : [0, 0.11, 0.28, 0.43, 0.58, 0.73, 0.88, 1],
          }}
        />
      ) : null}

      {highlighted ? (
        <span className="absolute top-3 bottom-3 left-0 w-0.5 rounded-full bg-ant-primary" />
      ) : null}

      <div className="relative min-w-0 flex-1">
        <div
          className={cn("flex min-w-0 items-center gap-2", {
            "opacity-65": disabled,
          })}
        >
          <span
            className={cn(
              "text-sm leading-snug",
              cell ? "text-pretty" : "truncate font-medium",
              disabled ? "text-ant-secondary" : "text-ant-text",
            )}
            id={labelId}
          >
            {translatePreferenceSetting(t, setting, "title")}
          </span>
          <PreferenceStatusBadge compact status={setting.status} />
        </div>
        {description ? (
          <div
            className={cn(
              "mt-0.5 text-xs leading-snug",
              disabled ? "text-ant-disabled" : "text-ant-secondary",
              { "break-all": setting.id === "localData.dataDirectory" },
            )}
          >
            {description}
          </div>
        ) : null}
      </div>

      <div className="relative flex shrink-0 justify-end opacity-90 transition-opacity group-hover:opacity-100 motion-reduce:transition-none">
        <PreferenceSettingControl
          disabled={disabled}
          labelId={labelId}
          onActionComplete={onActionComplete}
          onChange={onChange}
          setting={setting}
          settings={settings}
          storageLocation={storageLocation}
          value={value}
        />
      </div>
    </motion.div>
  );
};

export default PreferenceSettingRow;

/**
 * The data folder row shows the real current path; other settings use the schema text.
 */
function resolveSettingDescription(
  t: TFunction<"preferences">,
  setting: PreferenceSetting,
  storageLocation: StorageLocation | null,
) {
  if (setting.id === "localData.dataDirectory" && storageLocation) {
    return storageLocation.currentPath;
  }

  return translatePreferenceSetting(t, setting, "description");
}
