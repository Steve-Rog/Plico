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
import type {
  PreferenceSection as PreferenceSectionModel,
  PreferenceSetting,
  SettingValue,
} from "../types/preferences";
import { translatePreferenceSection } from "../utils/preferenceI18n";
import PreferenceSettingRow from "./PreferenceSettingRow";
import SourceAppsTransfer from "./SourceAppsTransfer";

interface PreferenceSectionProps {
  highlightedSettingId: string | null;
  highlightToken: number;
  section: PreferenceSectionModel;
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
  onChange: (setting: PreferenceSetting, value: SettingValue) => Promise<void>;
}

/**
 * One section of the Preferences main content.
 */
const PreferenceSection: FC<PreferenceSectionProps> = (props) => {
  const { t } = useTranslation(["preferences", "common"]);
  const {
    highlightedSettingId,
    highlightToken,
    section,
    settings,
    shouldReduceMotion,
    storageLocation,
    onActionComplete,
    onChange,
  } = props;
  const sourceAppsSettings = resolveSourceAppsSettings(section.settings);

  if (sourceAppsSettings) {
    return (
      <motion.section
        animate={{ opacity: 1 }}
        className="relative flex min-h-0 flex-1 scroll-mt-5 flex-col rounded-2 border border-ant-border-secondary bg-ant-container p-4"
        id={section.id}
        initial={{ opacity: 0 }}
        transition={{
          duration: shouldReduceMotion ? 0 : 0.12,
          ease: "easeOut",
        }}
      >
        <SourceAppsTransfer
          excludedAppsSetting={sourceAppsSettings.excludedApps}
          onChange={onChange}
          settings={settings}
        />
      </motion.section>
    );
  }

  return (
    <motion.section
      animate={{ opacity: 1 }}
      className="relative scroll-mt-5 overflow-hidden rounded-2 border border-ant-border-secondary bg-ant-container"
      id={section.id}
      initial={{ opacity: 0 }}
      transition={{
        duration: shouldReduceMotion ? 0 : 0.12,
        ease: "easeOut",
      }}
    >
      {/* The tab bar above already names the section; the heading stays for screen readers. */}
      <h2 className="sr-only">
        {translatePreferenceSection(t, section, "title")}
      </h2>

      <div>
        {section.settings.map((setting) => {
          return (
            <PreferenceSettingRow
              highlighted={setting.id === highlightedSettingId}
              highlightToken={highlightToken}
              key={setting.id}
              onActionComplete={onActionComplete}
              onChange={onChange}
              setting={setting}
              settings={settings}
              shouldReduceMotion={shouldReduceMotion}
              storageLocation={storageLocation}
            />
          );
        })}
      </div>
    </motion.section>
  );
};

export default PreferenceSection;

/**
 * Finds the settings the source-app section needs; when missing, falls back to generic rows.
 */
function resolveSourceAppsSettings(settings: PreferenceSetting[]) {
  const excludedApps = settings.find((setting) => {
    return setting.id === "source.excludedApps";
  });

  if (!excludedApps) return null;

  return { excludedApps };
}
