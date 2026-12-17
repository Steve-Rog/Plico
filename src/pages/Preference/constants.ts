/* @unocss-include */
import type { PreferenceTabId } from "./types/preferences";

export const APP_NAME_PLACEHOLDER = "Plico";

export const STORAGE_WARNING_BYTES = 1024 * 1024 * 1024;
export const STORAGE_ERROR_BYTES = 2 * 1024 * 1024 * 1024;
/** Least time between two storage measurements started by the window regaining focus. */
export const STORAGE_FOCUS_COOLDOWN_MS = 30_000;

interface PreferenceTabMeta {
  activeClass: string;
  icon: string;
}

export const PREFERENCE_TAB_META: Record<PreferenceTabId, PreferenceTabMeta> = {
  capture: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:clipboard-plus",
  },
  data: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:database",
  },
  devices: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:monitor-smartphone",
  },
  general: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:settings",
  },
  history: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:history",
  },
  paste: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:clipboard-paste",
  },
  shelf: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:panel-bottom",
  },
  shortcuts: {
    activeClass: "bg-ant-fill-secondary text-ant-text",
    icon: "i-lucide:keyboard",
  },
};

export const AUTOMATIC_PINBOARDS_SETTING_ID = "organizing.automaticPinboards";
