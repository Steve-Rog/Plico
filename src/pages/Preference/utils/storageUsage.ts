import { STORAGE_ERROR_BYTES, STORAGE_WARNING_BYTES } from "../constants";

/** How large the local data is: below 1 GB, from 1 GB, from 2 GB. */
export type StorageLevel = "normal" | "large" | "veryLarge";

/**
 * The size band of the local data total. The thresholds only decide when to warn: they are not a
 * quota, nothing stops at them.
 */
export function storageLevel(totalBytes: number): StorageLevel {
  if (totalBytes >= STORAGE_ERROR_BYTES) return "veryLarge";
  if (totalBytes >= STORAGE_WARNING_BYTES) return "large";

  return "normal";
}
