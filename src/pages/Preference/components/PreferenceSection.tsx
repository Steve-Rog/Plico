import { type FC, type RefObject, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type {
  ChangeStorageLocationResult,
  CleanCacheResult,
  ExportHistoryBackupResult,
  StorageLocation,
} from "@/commands";
import type { Settings } from "@/types/settings";
import { cn } from "@/utils/cn";
import { AUTOMATIC_PINBOARDS_SETTING_ID } from "../constants";
import type {
  PreferenceSection as PreferenceSectionModel,
  PreferenceSetting,
  SettingValue,
} from "../types/preferences";
import { translatePreferenceSection } from "../utils/preferenceI18n";
import AutomaticPinboards from "./AutomaticPinboards";
import IgnoredApps from "./IgnoredApps";
import LanDevices from "./LanDevices";
import PreferenceSettingRow from "./PreferenceSettingRow";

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
 * One titled group of settings in a Preferences page.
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
  const sectionRef = useRef<HTMLElement>(null);
  const [open, setOpen] = useState(section.advanced !== true);
  const highlighted = section.settings.some((setting) => {
    return setting.id === highlightedSettingId;
  });
  const title = translatePreferenceSection(t, section, "title");
  const devices = section.id === "lanSharing" || section.id === "pairedDevices";
  const automaticPinboards = section.id === "automaticPinboards";
  const sourceAppsSettings = resolveSourceAppsSettings(section.settings);
  /** These sections draw their own content, so the whole card carries the search highlight. */
  const ownLayout =
    devices || automaticPinboards || sourceAppsSettings !== null;

  useEffect(() => {
    if (highlighted) setOpen(true);
  }, [highlighted]);

  // The group is at the end of its page, so what it opens would stay below the edge.
  useEffect(() => {
    if (!section.advanced || !open) return;

    sectionRef.current?.scrollIntoView({ block: "nearest" });
  }, [open, section.advanced]);

  const toggle = () => {
    setOpen(!open);
  };

  function renderContent() {
    if (devices) {
      return (
        <LanDevices
          onCheckNetwork={onCheckLan}
          scrollParent={scrollParent}
          shouldReduceMotion={shouldReduceMotion}
          showPeers={section.id === "pairedDevices"}
        />
      );
    }

    if (automaticPinboards) {
      return <AutomaticPinboards settingId={AUTOMATIC_PINBOARDS_SETTING_ID} />;
    }

    if (sourceAppsSettings) {
      return (
        <div className="p-4">
          <IgnoredApps
            excludedAppsSetting={sourceAppsSettings.excludedApps}
            onChange={onChange}
            settings={settings}
          />
        </div>
      );
    }

    return section.settings.map((setting) => {
      if (setting.mergedInto) return null;

      return (
        <PreferenceSettingRow
          cell={section.grid}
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
    });
  }

  return (
    <section
      data-preference-setting-id={devices ? section.settings[0]?.id : void 0}
      id={section.id}
      ref={sectionRef}
    >
      <h2 className="mt-0 mb-2 px-1 font-semibold text-ant-secondary text-sm">
        {section.advanced ? (
          <button
            aria-expanded={open}
            className="flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 font-semibold text-ant-secondary text-sm transition-colors hover:text-ant-text motion-reduce:transition-none"
            onClick={toggle}
            type="button"
          >
            <i
              aria-hidden="true"
              className={cn(
                "i-lucide:chevron-right text-base transition-transform motion-reduce:transition-none",
                { "rotate-90": open },
              )}
            />
            {title}
          </button>
        ) : (
          title
        )}
      </h2>

      {section.caption ? (
        <p className="mt-0 mb-2 px-1 text-ant-secondary text-xs">
          {translatePreferenceSection(t, section, "description")}
        </p>
      ) : null}

      {open ? (
        <div
          className={cn("relative rounded-2", {
            "grid grid-cols-2 py-1.5": section.grid,
            "overflow-hidden border border-ant-border-secondary bg-ant-container":
              section.id !== "pairedDevices",
            "ring-1 ring-ant-primary":
              ownLayout && section.settings[0]?.id === highlightedSettingId,
          })}
        >
          {renderContent()}
        </div>
      ) : null}
    </section>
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
