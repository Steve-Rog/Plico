/**
 * Local data: storage usage and location, resource cache, log folder and history backups.
 */

import { invoke } from "@tauri-apps/api/core";
import { TAURI_COMMAND } from "@/constants/commands";
import i18n from "@/i18n";
import { getMessageApi } from "@/utils/feedback";
import { log } from "@/utils/log";
import { call, toAppError } from "./core";
import type {
  BackupContainerMode,
  BackupReceivedPayload,
  ChangeStorageLocationResult,
  CleanCacheResult,
  ExportHistoryBackupOptions,
  ExportHistoryBackupResult,
  ImportHistoryBackupInput,
  ImportHistoryBackupOptions,
  ImportHistoryBackupResult,
  InspectHistoryBackupInput,
  PreferenceDirectoryTarget,
  StorageLocation,
  StorageUsage,
} from "./types";

/**
 * Sizes of the local database, resource cache and settings file.
 */
export const getStorageUsage = () => {
  return call<StorageUsage>(
    TAURI_COMMAND.GET_STORAGE_USAGE,
    "commands:labels.loadStorageUsage",
  );
};

/**
 * The current data folder.
 */
export const getStorageLocation = () => {
  return call<StorageLocation>(
    TAURI_COMMAND.GET_STORAGE_LOCATION,
    "commands:labels.loadStorageLocation",
  );
};

/**
 * Moves the data under the parent folder the user picked and switches the running app to it.
 */
export const changeStorageLocation = async (targetParentDir: string) => {
  const result = await call<ChangeStorageLocationResult>(
    TAURI_COMMAND.CHANGE_STORAGE_LOCATION,
    "commands:labels.changeStorageLocation",
    { targetParentDir },
  );

  getMessageApi().success(i18n.t("commands:messages.storageLocationChanged"));

  return result;
};

/**
 * Moves the data back to the default folder and switches the running app to it.
 */
export const resetStorageLocation = async () => {
  const result = await call<ChangeStorageLocationResult>(
    TAURI_COMMAND.RESET_STORAGE_LOCATION,
    "commands:labels.resetStorageLocation",
  );

  getMessageApi().success(i18n.t("commands:messages.storageLocationReset"));

  return result;
};

/**
 * Cleans resource cache files no history item or resource index refers to.
 */
export const cleanResourceCache = async () => {
  const result = await call<CleanCacheResult>(
    TAURI_COMMAND.CLEAN_RESOURCE_CACHE,
    "commands:labels.cleanCache",
  );

  const messageKey =
    result.removedFiles === 0 && result.removedBytes === 0
      ? "commands:messages.cacheAlreadyClean"
      : "commands:messages.cacheCleaned";

  getMessageApi().success(
    i18n.t(messageKey, {
      count: result.removedFiles,
      size: formatCommandBytes(result.removedBytes),
    }),
  );

  return result;
};

/**
 * Opens a fixed local folder from Preferences: the data folder or the log folder.
 */
export const openPreferenceDirectory = (target: PreferenceDirectoryTarget) => {
  return call<void>(
    TAURI_COMMAND.OPEN_PREFERENCE_DIRECTORY,
    "commands:labels.openDirectory",
    {
      target,
    },
  );
};

/**
 * Exports the history database, resources and settings as a `.plicobak` backup.
 */
export const exportHistoryBackup = async (
  targetPath: string,
  options: ExportHistoryBackupOptions,
) => {
  const result = await call<ExportHistoryBackupResult>(
    TAURI_COMMAND.EXPORT_HISTORY_BACKUP,
    "commands:labels.exportBackup",
    {
      options,
      targetPath,
    },
  );

  getMessageApi().success(
    i18n.t("commands:messages.backupExported", {
      count: result.itemCount,
      size: formatCommandBytes(result.totalBytes),
    }),
  );

  return result;
};

/**
 * Recognizes a `.plicobak` file and hands it to the Preferences import dialog.
 */
export const inspectHistoryBackup = (input: InspectHistoryBackupInput) => {
  return call<BackupContainerMode>(
    TAURI_COMMAND.INSPECT_HISTORY_BACKUP,
    "commands:labels.inspectBackup",
    { input },
  );
};

/**
 * Takes the backup-received event Rust kept while Preferences was being rebuilt, for the first
 * render after the rebuild.
 * When a backup is opened after Preferences was released for being idle, the event cannot reach
 * a frontend not mounted yet, so it is pulled here.
 * No toast on failure: an internal catch-up signal, only logged.
 */
export const takePendingBackup = async () => {
  try {
    return await invoke<BackupReceivedPayload | null>(
      TAURI_COMMAND.TAKE_PENDING_BACKUP,
    );
  } catch (error) {
    log.error("take pending backup failed", toAppError(error));

    return null;
  }
};

/**
 * Imports history and/or settings from a `.plicobak` backup.
 */
export const importHistoryBackup = async (
  input: ImportHistoryBackupInput,
  options: ImportHistoryBackupOptions,
) => {
  const result = await call<ImportHistoryBackupResult>(
    TAURI_COMMAND.IMPORT_HISTORY_BACKUP,
    "commands:labels.importBackup",
    {
      input,
      options,
    },
  );

  getMessageApi().success(
    i18n.t(
      result.strategy === "overwrite"
        ? "commands:messages.backupOverwriteImported"
        : "commands:messages.backupImported",
      {
        imported: result.importedItems,
        skipped: result.skippedItems,
      },
    ),
  );

  return result;
};

/**
 * Light byte formatting for command toasts, so the Preferences utilities do not depend on this
 * module.
 */
const formatCommandBytes = (bytes: number) => {
  if (bytes < 1024) return `${bytes} B`;

  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unitIndex = 0;

  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }

  return `${value.toFixed(value >= 10 ? 1 : 2)} ${units[unitIndex]}`;
};
