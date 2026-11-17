import { useSnapshot } from "valtio";
import { DEFAULT_SHELF_SHORTCUTS } from "@/constants/clipboardShortcuts";
import { settingsState } from "@/stores/settings";
import type { ShelfShortcuts } from "@/types/settings";

/**
 * The current letters of the clipboard window's editable ⌘ / Ctrl actions, from the settings
 * mirror; today's keys until the first settings snapshot arrives.
 */
export const useShelfShortcuts = (): ShelfShortcuts => {
  const settings = useSnapshot(settingsState);

  return settings.shortcuts?.shelf ?? DEFAULT_SHELF_SHORTCUTS;
};
