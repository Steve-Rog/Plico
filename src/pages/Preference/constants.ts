/* @unocss-include */
import type { PreferenceTabId } from "./types/preferences";

export const APP_NAME_PLACEHOLDER = "Plico";

export const STORAGE_WARNING_BYTES = 1024 * 1024 * 1024;
export const STORAGE_ERROR_BYTES = 2 * 1024 * 1024 * 1024;
/** Least time between two storage measurements started by the window regaining focus. */
export const STORAGE_FOCUS_COOLDOWN_MS = 30_000;
/** How often a search jump looks for its row while the new page is still fading in. */
export const HIGHLIGHT_SCROLL_RETRY_MS = 50;

export const PREFERENCE_TAB_ICONS: Record<PreferenceTabId, string> = {
  capture: "i-lucide:clipboard-plus",
  data: "i-lucide:database",
  devices: "i-lucide:monitor-smartphone",
  general: "i-lucide:settings",
  history: "i-lucide:history",
  paste: "i-lucide:clipboard-paste",
  pinboards: "i-lucide:folders",
  privacy: "i-lucide:shield-check",
  shelf: "i-lucide:panel-bottom",
  shortcuts: "i-lucide:keyboard",
};

export const AUTOMATIC_PINBOARDS_SETTING_ID = "organizing.automaticPinboards";
