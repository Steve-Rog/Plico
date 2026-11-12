import type { Settings } from "@/types/settings";

/**
 * The bottom bar (Paste-style shelf) draws its own square cards: line count, image height, the
 * original-on-hover title swap and the hover action buttons only apply to the vertical list.
 */
export const isShelfLayout = (settings: Settings) => {
  return settings.clipboard.window.position === "bottom";
};
