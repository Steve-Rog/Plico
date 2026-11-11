import { STORAGE_ERROR_BYTES, STORAGE_WARNING_BYTES } from "../constants";

interface StorageToneClass {
  bg: string;
  text: string;
}

/**
 * Formats a byte count as the compact storage label of the sidebar.
 */
export function formatBytes(bytes: number) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = bytes;
  let unitIndex = 0;

  while (size >= 1024 && unitIndex < units.length - 1) {
    size /= 1024;
    unitIndex += 1;
  }

  const digits = unitIndex === 0 || size >= 10 ? 0 : 1;

  return `${size.toFixed(digits)} ${units[unitIndex]}`;
}

/**
 * The size band of the local data total, as discrete widths (no inline style).
 */
export function storageMeterClass(totalBytes: number) {
  if (totalBytes <= 0) return "w-1/5";
  if (totalBytes >= STORAGE_ERROR_BYTES) return "w-full";
  if (totalBytes >= STORAGE_WARNING_BYTES) return "w-3/5";

  return "w-1/5";
}

/**
 * The target band of the current total, for the "current / target" display.
 */
export function storageTargetBytes(totalBytes: number) {
  if (totalBytes < STORAGE_WARNING_BYTES) return STORAGE_WARNING_BYTES;

  return STORAGE_ERROR_BYTES;
}

/**
 * Status color by the local data total: green when low, yellow when medium, red when high.
 */
export function storageToneClass(totalBytes: number): StorageToneClass {
  if (totalBytes >= STORAGE_ERROR_BYTES) {
    return { bg: "bg-ant-error", text: "text-ant-error" };
  }

  if (totalBytes >= STORAGE_WARNING_BYTES) {
    return { bg: "bg-ant-warning", text: "text-ant-warning" };
  }

  return { bg: "bg-ant-primary", text: "text-ant-primary" };
}
