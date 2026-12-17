const MORE_MENU_GROUP_PREFIX = "group:";

export type MoreMenuGroupKey = `group:${string}`;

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
