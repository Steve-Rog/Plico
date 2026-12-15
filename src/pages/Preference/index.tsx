import { getName, getVersion } from "@tauri-apps/api/app";
import { useEventListener, useMount } from "ahooks";
import type { GetRef, Input } from "antd";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import type { ChangeEvent, FC } from "react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  type BackupReceivedPayload,
  type ChangeStorageLocationResult,
  type CleanCacheResult,
  type ExportHistoryBackupResult,
  getStorageLocation,
  getStorageUsage,
  type ImportHistoryBackupResult,
  type StorageLocation,
  type StorageUsage,
  takePendingBackup,
  takePendingPreferenceHighlight,
} from "@/commands";
import ScrollArea from "@/components/ScrollArea";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import { settingsState } from "@/stores/settings";
import { preloadSourceApps, reloadSourceApps } from "@/stores/sourceApps";
import type { Settings } from "@/types/settings";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { log } from "@/utils/log";
import BackupImportModal from "./components/BackupImportModal";
import { LanDevicesProvider } from "./components/LanDevicesProvider";
import PreferenceHeader from "./components/PreferenceHeader";
import PreferenceSection from "./components/PreferenceSection";
import PreferenceSidebar from "./components/PreferenceSidebar";
import { preferenceTabs } from "./config/preferenceSchema";
import { STORAGE_FOCUS_COOLDOWN_MS } from "./constants";
import {
  commitSettingChange,
  settingValuesEqual,
} from "./services/preferenceSettings";
import type {
  PreferenceSetting,
  PreferenceStorageState,
  PreferenceTabId,
  SettingValue,
} from "./types/preferences";
import {
  resetContentScroll,
  scrollHighlightedSetting,
} from "./utils/preferenceScroll";
import {
  type PreferenceSearchResult,
  searchPreferenceSettings,
} from "./utils/preferenceSearch";

type PreferenceHighlightTarget = {
  settingId: string;
  token: number;
};

interface AppMetadata {
  name: string;
  version: string;
}

/**
 * Plico Preferences: settings grouped by how users think about them, not by code module.
 */
const Preference: FC = () => {
  const { t } = useTranslation("preferences");
  const settings = useSnapshot(settingsState) as Settings;
  const shouldReduceMotion = useReducedMotion();
  const reduceMotion = shouldReduceMotion === true;
  const contentRef = useRef<HTMLDivElement | null>(null);
  /** Id of the latest storage measurement: an older one finishing later is ignored. */
  const storageRequestRef = useRef(0);
  /** When the shown storage size was last measured (ms), for the focus cooldown. */
  const storageMeasuredAtRef = useRef(0);
  const [activeTabId, setActiveTabId] = useState<PreferenceTabId>("record");
  const [activeSectionId, setActiveSectionId] = useState("capture");
  const searchInputRef = useRef<GetRef<typeof Input>>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [highlightTarget, setHighlightTarget] =
    useState<PreferenceHighlightTarget | null>(null);
  const [appMetadata, setAppMetadata] = useState<AppMetadata>({
    name: "",
    version: "",
  });
  const [storageState, setStorageState] =
    useState<PreferenceStorageState>("loading");
  const [storageUsage, setStorageUsage] = useState<StorageUsage | null>(null);
  const [storageLocation, setStorageLocation] =
    useState<StorageLocation | null>(null);
  const [backupImportTarget, setBackupImportTarget] =
    useState<BackupReceivedPayload | null>(null);

  const activeTab =
    preferenceTabs.find((tab) => {
      return tab.id === activeTabId;
    }) ?? preferenceTabs[0];
  const searchResults = useMemo(() => {
    return searchPreferenceSettings(searchQuery, t);
  }, [searchQuery, t]);
  const activeSection =
    activeTab.sections.find((section) => {
      return section.id === activeSectionId;
    }) ?? activeTab.sections[0];
  const isSourceSection = activeSection?.id === "source";

  const handleSearchChange = (event: ChangeEvent<HTMLInputElement>) => {
    setSearchQuery(event.target.value);
  };

  const clearSearch = () => {
    setSearchQuery("");
  };

  /**
   * ⌘F / Ctrl+F goes to the settings search, unless a dialog is open over the page.
   */
  const handleWindowKeyDown = (event: KeyboardEvent) => {
    const command = isMac ? event.metaKey : event.ctrlKey;
    if (!command || event.altKey || event.shiftKey) return;
    if (event.key.toLowerCase() !== "f") return;
    if (
      event.target instanceof Element &&
      event.target.closest("[role='dialog']")
    ) {
      return;
    }

    event.preventDefault();
    searchInputRef.current?.focus({ cursor: "all" });
  };

  useEventListener("keydown", handleWindowKeyDown);

  const handleTabSelect = (nextTabId: PreferenceTabId) => {
    const nextTab =
      preferenceTabs.find((tab) => {
        return tab.id === nextTabId;
      }) ?? preferenceTabs[0];
    const nextSectionId = nextTab.sections[0]?.id ?? "";

    setActiveTabId(nextTabId);
    setActiveSectionId(nextSectionId);
    resetContentScroll(contentRef.current);
  };

  const handleSectionSelect = (sectionId: string) => {
    setActiveSectionId(sectionId);
    resetContentScroll(contentRef.current);
  };

  const handlePickSearchResult = (result: PreferenceSearchResult) => {
    setActiveTabId(result.tab.id);
    setActiveSectionId(result.section.id);
    setSearchQuery("");
    highlightSetting(result.setting.id);
  };

  /**
   * Switches to the tab of a setting and scrolls to it with a highlight.
   */
  const highlightSetting = (settingId: string) => {
    const target = findPreferenceSetting(settingId);
    if (!target) return;

    setActiveTabId(target.tab.id);
    setActiveSectionId(target.section.id);
    setSearchQuery("");
    setHighlightTarget((currentTarget) => {
      return {
        settingId,
        token: (currentTarget?.token ?? 0) + 1,
      };
    });
  };

  const handleSettingChange = async (
    setting: PreferenceSetting,
    value: SettingValue,
  ) => {
    if (!setting.path) return;

    const currentValue = setting.value?.(settings);
    if (currentValue === void 0) return;
    if (settingValuesEqual(currentValue, value)) return;

    try {
      await commitSettingChange(setting, value);
    } catch {
      // The commands layer already showed the error toast; the settings mirror waits for the
      // Rust event.
    }
  };

  const highlightBackupImport = () => {
    setActiveTabId("data");
    setActiveSectionId("backup");
    setHighlightTarget((currentTarget) => {
      return {
        settingId: "backup.importHistory",
        token: (currentTarget?.token ?? 0) + 1,
      };
    });
  };

  const handleBackupReceived = (payload: BackupReceivedPayload) => {
    highlightBackupImport();
    setBackupImportTarget(payload);
  };

  /**
   * Closes the backup import dialog and drops the received file path.
   */
  const closeBackupImportModal = () => {
    setBackupImportTarget(null);
  };

  /**
   * Refreshes the storage usage after an import.
   */
  const handleBackupImported = (_result: ImportHistoryBackupResult) => {
    closeBackupImportModal();
    void initializeStorageUsage();
  };

  const handleActionComplete = (
    setting: PreferenceSetting,
    result?:
      | ChangeStorageLocationResult
      | CleanCacheResult
      | ExportHistoryBackupResult,
  ) => {
    if (result && "location" in result) {
      showStorageUsage(result.storageUsage);
      setStorageLocation(result.location);
      return;
    }

    if (result && "storageUsage" in result) {
      showStorageUsage(result.storageUsage);
      return;
    }

    if (
      setting.id.startsWith("localData.") ||
      setting.id.startsWith("backup.")
    ) {
      void initializeStorageUsage();
    }
  };

  /**
   * Shows a fresh storage size and makes any measurement still running stale.
   */
  const showStorageUsage = (usage: StorageUsage) => {
    storageRequestRef.current += 1;
    storageMeasuredAtRef.current = Date.now();
    setStorageUsage(usage);
    setStorageState("ready");
  };

  /**
   * Loads the recursive size of the current environment's data folder for the sidebar. Latest
   * wins: a measurement that finishes after a newer one is dropped. A refresh keeps the last value
   * on screen until the new one arrives, and a failed refresh keeps it too (only a first failure
   * shows the error).
   */
  const initializeStorageUsage = async () => {
    storageRequestRef.current += 1;
    const requestId = storageRequestRef.current;

    if (storageMeasuredAtRef.current === 0) setStorageState("loading");

    try {
      const [usage, location] = await Promise.all([
        getStorageUsage(),
        getStorageLocation(),
      ]);
      if (requestId !== storageRequestRef.current) return;

      showStorageUsage(usage);
      setStorageLocation(location);
    } catch (error) {
      if (requestId !== storageRequestRef.current) return;

      log.warn("load storage usage failed", error);
      if (storageMeasuredAtRef.current === 0) setStorageState("error");
    }
  };

  /**
   * Reads the display name and version from the Tauri app metadata, instead of writing package
   * info in the frontend.
   */
  const initializeAppMetadata = async () => {
    try {
      const [name, version] = await Promise.all([getName(), getVersion()]);

      setAppMetadata({ name, version });
    } catch (error) {
      log.warn("load app metadata failed", error);
    }
  };

  /**
   * The window stays loaded while hidden, so the size is measured again when it comes back; not
   * more than once every 30 s, since focus also returns after every dialog and app switch.
   */
  const handleWindowFocus = () => {
    if (Date.now() - storageMeasuredAtRef.current < STORAGE_FOCUS_COOLDOWN_MS) {
      return;
    }

    void initializeStorageUsage();
  };

  useEventListener("focus", handleWindowFocus, { target: window });

  useMount(async () => {
    void initializeStorageUsage();
    void initializeAppMetadata();
    void preloadSourceApps();

    // When the window is rebuilt after an idle release, backup-received / highlight events can no
    // longer be pushed to the fresh frontend, so the kept values are pulled.
    const pendingBackup = await takePendingBackup();

    if (pendingBackup) {
      handleBackupReceived(pendingBackup);
    }

    const pendingHighlight = await takePendingPreferenceHighlight();

    if (pendingHighlight) {
      highlightSetting(pendingHighlight);
    }
  });

  useTauriListen(TAURI_EVENT.BACKUP_RECEIVED, (event) => {
    handleBackupReceived(event.payload);
  });

  useTauriListen(TAURI_EVENT.PREFERENCE_HIGHLIGHT_SETTING, (event) => {
    highlightSetting(event.payload.settingId);
  });

  useEffect(() => {
    if (!highlightTarget) return;

    const scrollTimer = window.setTimeout(
      () => {
        scrollHighlightedSetting(
          contentRef.current,
          highlightTarget.settingId,
          reduceMotion,
        );
      },
      reduceMotion ? 0 : 140,
    );
    const clearTimer = window.setTimeout(
      () => {
        setHighlightTarget((currentTarget) => {
          if (!currentTarget) return currentTarget;
          if (currentTarget.token !== highlightTarget.token) {
            return currentTarget;
          }

          return null;
        });
      },
      reduceMotion ? 1200 : 2200,
    );

    return () => {
      window.clearTimeout(scrollTimer);
      window.clearTimeout(clearTimer);
    };
  }, [highlightTarget, reduceMotion]);

  useEffect(() => {
    if (!isSourceSection) return;

    void reloadSourceApps();
  }, [isSourceSection]);

  if (!activeTab) return null;

  return (
    <div className="h-screen overflow-hidden bg-ant-layout text-ant-text">
      <motion.div
        animate={{ opacity: 1, y: 0 }}
        className="flex h-full overflow-hidden bg-ant-layout"
        data-tauri-drag-region
        initial={{ opacity: 0, y: reduceMotion ? 0 : 6 }}
        transition={{ duration: reduceMotion ? 0 : 0.18, ease: "easeOut" }}
      >
        <PreferenceSidebar
          activeTabId={activeTabId}
          appName={appMetadata.name}
          appVersion={appMetadata.version}
          onTabSelect={handleTabSelect}
          storageState={storageState}
          storageUsage={storageUsage}
        />

        <main className="flex min-w-0 flex-1 flex-col overflow-hidden bg-ant-layout">
          <PreferenceHeader
            activeSectionId={activeSectionId}
            activeTab={activeTab}
            onPickSearchResult={handlePickSearchResult}
            onSearchChange={handleSearchChange}
            onSearchClear={clearSearch}
            onSectionSelect={handleSectionSelect}
            searchInputRef={searchInputRef}
            searchQuery={searchQuery}
            searchResults={searchResults}
            shouldReduceMotion={reduceMotion}
          />

          <ScrollArea
            className="min-h-0 flex-1"
            contentClassName="p-6"
            data-tauri-drag-region
            ref={contentRef}
          >
            <LanDevicesProvider active={activeTabId === "devices"}>
              <AnimatePresence mode="wait">
                {activeSection ? (
                  <motion.div
                    animate={{ opacity: 1 }}
                    className={cn(
                      "flex flex-col",
                      isSourceSection ? "h-full max-w-none" : "max-w-228",
                    )}
                    exit={{ opacity: 0 }}
                    initial={{ opacity: 0 }}
                    key={`${activeTabId}-${activeSection.id}`}
                    transition={{
                      duration: reduceMotion ? 0 : 0.12,
                      ease: "easeOut",
                    }}
                  >
                    <PreferenceSection
                      highlightedSettingId={highlightTarget?.settingId ?? null}
                      highlightToken={highlightTarget?.token ?? 0}
                      onActionComplete={handleActionComplete}
                      onChange={handleSettingChange}
                      scrollParent={contentRef}
                      section={activeSection}
                      settings={settings}
                      shouldReduceMotion={reduceMotion}
                      storageLocation={storageLocation}
                    />
                  </motion.div>
                ) : null}
              </AnimatePresence>
            </LanDevicesProvider>
          </ScrollArea>
        </main>
      </motion.div>

      <BackupImportModal
        onCancel={closeBackupImportModal}
        onImported={handleBackupImported}
        open={backupImportTarget !== null}
        target={backupImportTarget}
      />
    </div>
  );
};

/**
 * Finds a setting and where it sits in the full Preferences schema.
 */
function findPreferenceSetting(settingId: string) {
  for (const tab of preferenceTabs) {
    for (const section of tab.sections) {
      const setting = section.settings.find((item) => {
        return item.id === settingId;
      });
      if (!setting) continue;

      return { section, setting, tab };
    }
  }

  return null;
}

export default Preference;
