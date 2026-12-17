import type { ClipboardGroupRecord } from "@/types/clipboard";

const MORE_MENU_GROUP_PREFIX = "group:";

export type MoreMenuGroupKey = `group:${string}`;

/**
 * Cycles through the visible pinboards; with none selected, forward takes the first, backward
 * the last.
 */
export function selectAdjacentCustomGroup(
  groups: ClipboardGroupRecord[],
  groupId: string | null,
  reverse: boolean,
) {
  if (groups.length === 0) return null;

  const currentIndex = groupId
    ? groups.findIndex((record) => {
        return record.id === groupId;
      })
    : -1;

  if (reverse) {
    if (currentIndex === -1) return groups[groups.length - 1]?.id ?? null;

    return (
      groups[(currentIndex - 1 + groups.length) % groups.length]?.id ?? null
    );
  }

  if (currentIndex === -1) return groups[0]?.id ?? null;

  return groups[(currentIndex + 1) % groups.length]?.id ?? null;
}

/**
 * Builds a pinboard key in the "more" menu.
 */
export function buildMoreMenuGroupKey(id: string): MoreMenuGroupKey {
  return `${MORE_MENU_GROUP_PREFIX}${id}`;
}

/**
 * Parses the custom pinboard id from a "more" menu key.
 */
export function parseMoreMenuGroupId(key: string) {
  if (!key.startsWith(MORE_MENU_GROUP_PREFIX)) return null;

  return key.slice(MORE_MENU_GROUP_PREFIX.length);
}
