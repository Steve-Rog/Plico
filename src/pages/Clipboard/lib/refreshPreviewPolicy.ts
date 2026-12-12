/**
 * Combines refresh triggers. A local trigger allows fetches even if a LAN receive was pending.
 * A null policy means there was no pending refresh.
 */
export const mergeRefreshPreviewPolicy = (
  pendingCacheOnly: boolean | null,
  cacheOnly: boolean,
): boolean => {
  return (pendingCacheOnly ?? true) && cacheOnly;
};
