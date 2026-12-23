import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { StorageUsage } from "@/commands";
import UpdateCard from "@/components/UpdateCard";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { preferenceTabs } from "../config/preferenceSchema";
import { APP_NAME_PLACEHOLDER, PREFERENCE_TAB_ICONS } from "../constants";
import type {
  PreferenceStorageState,
  PreferenceTabId,
} from "../types/preferences";
import { translatePreferenceTab } from "../utils/preferenceI18n";
import PreferenceStorageUsagePanel from "./PreferenceStorageUsagePanel";

interface PreferenceSidebarProps {
  activeTabId: PreferenceTabId;
  appName: string;
  appVersion: string;
  storageState: PreferenceStorageState;
  storageUsage: StorageUsage | null;
  onTabSelect: (tabId: PreferenceTabId) => void;
}

/**
 * Left sidebar of Preferences: app identity, top-level tabs and local storage overview.
 */
const PreferenceSidebar: FC<PreferenceSidebarProps> = (props) => {
  const { t } = useTranslation("preferences");
  const {
    activeTabId,
    appName,
    appVersion,
    storageState,
    storageUsage,
    onTabSelect,
  } = props;
  const appNameLabel = appName.length > 0 ? appName : APP_NAME_PLACEHOLDER;
  const appVersionLabel = appVersion.length > 0 ? `v${appVersion}` : "";

  // The side bar scrolls as a whole when the window is too short for the tabs, the update card and
  // the storage panel together: the tabs stay on top, the storage panel stays reachable.
  return (
    <aside
      className="flex w-56 shrink-0 flex-col overflow-y-auto border-ant-border-secondary border-r bg-ant-container"
      data-tauri-drag-region
    >
      <div
        className={cn("flex items-center gap-2 px-4 py-3", {
          "pt-10": isMac,
        })}
      >
        <img
          alt=""
          className="size-8 shrink-0 object-contain"
          draggable={false}
          src="/logo.png"
        />
        <div className="flex h-full flex-col justify-between">
          <div className="font-semibold text-ant-text text-base leading-none">
            {appNameLabel}
          </div>
          {appVersionLabel.length > 0 && (
            <div className="text-ant-tertiary text-xs">{appVersionLabel}</div>
          )}
        </div>
      </div>

      <nav
        className="flex flex-1 flex-col gap-0.5 px-3 pb-3"
        data-tauri-drag-region
      >
        {preferenceTabs.map((tab) => {
          const selected = tab.id === activeTabId;
          const handleClick = () => {
            onTabSelect(tab.id);
          };

          return (
            <button
              aria-current={selected ? "page" : void 0}
              className={cn(
                "group relative flex h-8 w-full shrink-0 cursor-pointer items-center gap-2 rounded-1.75 border-0 bg-transparent px-2 text-left transition-colors motion-reduce:transition-none",
                selected
                  ? "bg-ant-fill-secondary text-ant-text"
                  : "text-ant-secondary hover:bg-ant-fill-tertiary hover:text-ant-text",
              )}
              key={tab.id}
              onClick={handleClick}
              type="button"
            >
              <span
                className={cn(
                  "flex size-6 shrink-0 items-center justify-center text-base transition-colors motion-reduce:transition-none",
                  selected
                    ? "text-ant-primary"
                    : "text-ant-tertiary group-hover:text-ant-secondary",
                )}
              >
                <i
                  aria-hidden="true"
                  className={PREFERENCE_TAB_ICONS[tab.id]}
                />
              </span>
              <span className="min-w-0 flex-1 truncate font-medium text-sm leading-tight">
                {translatePreferenceTab(t, tab)}
              </span>
            </button>
          );
        })}
      </nav>

      <div className="px-3 pb-2 empty:hidden">
        <UpdateCard />
      </div>

      <PreferenceStorageUsagePanel
        state={storageState}
        storageUsage={storageUsage}
      />
    </aside>
  );
};

export default PreferenceSidebar;
