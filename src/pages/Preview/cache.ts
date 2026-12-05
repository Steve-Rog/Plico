import type { ClipboardPreviewPayload } from "@/commands";
import { PREVIEW_CACHE_LIMIT } from "./constants";

/**
 * Reads the latest payload of an item from the LRU cache; a hit refreshes its insertion order.
 */
export function readCachedPayload(
  cache: Map<string, ClipboardPreviewPayload>,
  itemId: string,
  redactSecrets: boolean,
) {
  const keyPrefix = `${itemId}:`;
  const keySuffix = `:${redactSecrets ? "redacted" : "full"}`;
  const key = [...cache.keys()].find((entryKey) => {
    return entryKey.startsWith(keyPrefix) && entryKey.endsWith(keySuffix);
  });

  if (!key) return null;

  const cached = cache.get(key) ?? null;
  if (cached) {
    cache.delete(key);
    cache.set(key, cached);
  }

  return cached;
}

/**
 * Drops every cached payload of an item. An edited text keeps its `updatedAt`, so the key alone
 * cannot tell the old text from the new one.
 */
export function forgetCachedPayload(
  cache: Map<string, ClipboardPreviewPayload>,
  itemId: string,
) {
  const keyPrefix = `${itemId}:`;

  for (const key of [...cache.keys()]) {
    if (key.startsWith(keyPrefix)) cache.delete(key);
  }
}

/**
 * Stores the latest preview payload; the key includes updatedAt so stale content is never reused.
 */
export function writeCachedPayload(
  cache: Map<string, ClipboardPreviewPayload>,
  nextPayload: ClipboardPreviewPayload,
  redactSecrets: boolean,
) {
  cache.set(cacheKey(nextPayload, redactSecrets), nextPayload);

  while (cache.size > PREVIEW_CACHE_LIMIT) {
    const [oldestKey] = cache.keys();
    if (!oldestKey) return;

    cache.delete(oldestKey);
  }
}

/**
 * Builds the cache key of a preview payload.
 */
export function cacheKey(
  payload: ClipboardPreviewPayload,
  redactSecrets = payload.isSensitive,
) {
  return `${payload.id}:${payload.updatedAt}:${redactSecrets ? "redacted" : "full"}`;
}
