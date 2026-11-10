import type { ClipboardItem } from "@/types/clipboard";

/**
 * Pinboards an item belongs to. Rust sends them comma-separated (`group_concat`).
 */
export const getItemGroupIds = (item: Pick<ClipboardItem, "groupIds">) => {
  if (!item.groupIds) return [];

  return item.groupIds.split(",").filter(Boolean);
};
