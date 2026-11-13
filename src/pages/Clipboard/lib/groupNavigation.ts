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
 * Arrow keys cycle through the fixed categories; with none selected, starts from the end the
 * arrow points to.
 */
export function getAdjacentCategory<T>(
  options: readonly T[],
  current: T | null,
  direction: -1 | 1,
) {
  const currentIndex = current === null ? -1 : options.indexOf(current);
  const startIndex = direction === 1 ? -1 : options.length;
  const nextIndex =
    (currentIndex === -1 ? startIndex + direction : currentIndex + direction) %
    options.length;
  const normalizedIndex = (nextIndex + options.length) % options.length;

  return options[normalizedIndex];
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
