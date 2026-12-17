import { motion } from "motion/react";
import type { FC, RefObject } from "react";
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
import { AUTOMATIC_PINBOARDS_SETTING_ID } from "../constants";
import type {
  PreferenceSection as PreferenceSectionModel,
  PreferenceSetting,
  SettingValue,
} from "../types/preferences";
import { translatePreferenceSection } from "../utils/preferenceI18n";
import AutomaticPinboards from "./AutomaticPinboards";
import LanDevices from "./LanDevices";
import PreferenceSettingRow from "./PreferenceSettingRow";
import SourceAppsTransfer from "./SourceAppsTransfer";

interface PreferenceSectionProps {
  highlightedSettingId: string | null;
  highlightToken: number;
  section: PreferenceSectionModel;
  scrollParent: RefObject<HTMLDivElement | null>;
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
  onCheckLan: () => void;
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
    scrollParent,
    settings,
    shouldReduceMotion,
    storageLocation,
    onActionComplete,
    onCheckLan,
    onChange,
  } = props;
  const devices = section.id === "lanSharing" || section.id === "pairedDevices";
  const automaticPinboards = section.id === "automaticPinboards";
  const sourceAppsSettings = resolveSourceAppsSettings(section.settings);

  if (sourceAppsSettings) {
    return (
      <motion.section
        animate={{ opacity: 1 }}
        className="relative flex min-h-0 flex-1 scroll-mt-5 flex-col rounded-2 border border-ant-border-secondary bg-ant-container p-4"
        id={section.id}
        initial={{ opacity: 0 }}
        transition={
          shouldReduceMotion ? INSTANT : motionTransition("press", "linear")
        }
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
      className={cn(
        "relative scroll-mt-5 overflow-hidden rounded-2 border border-ant-border-secondary bg-ant-container",
        {
          "ring-1 ring-ant-primary":
            (devices && section.settings[0]?.id === highlightedSettingId) ||
            (automaticPinboards &&
              highlightedSettingId === AUTOMATIC_PINBOARDS_SETTING_ID),
        },
      )}
      data-preference-setting-id={devices ? section.settings[0]?.id : void 0}
      id={section.id}
      initial={{ opacity: 0 }}
      transition={
        shouldReduceMotion ? INSTANT : motionTransition("press", "linear")
      }
    >
      {devices ? (
        <LanDevices
          onCheckNetwork={onCheckLan}
          scrollParent={scrollParent}
          shouldReduceMotion={shouldReduceMotion}
          showPeers={section.id === "pairedDevices"}
        />
      ) : automaticPinboards ? (
        <AutomaticPinboards settingId={AUTOMATIC_PINBOARDS_SETTING_ID} />
      ) : (
        <>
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
        </>
      )}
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
