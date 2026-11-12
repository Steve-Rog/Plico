/**
 * Update window and updater commands (the updater is off for now).
 */

import { TAURI_COMMAND } from "@/constants/commands";
import { call } from "./core";
import type { AppUpdateStatus, UpdateMetadata } from "./types";

/**
 * Opens the software update window.
 */
export const openUpdateWindow = () => {
  return call<void>(
    TAURI_COMMAND.OPEN_UPDATE_WINDOW,
    "commands:labels.openUpdateWindow",
  );
};

/**
 * Reads the current update state; no network request.
 */
export const getUpdateStatus = () => {
  return call<AppUpdateStatus>(
    TAURI_COMMAND.GET_UPDATE_STATUS,
    "commands:labels.loadUpdateStatus",
  );
};

/**
 * Checks for updates by hand.
 */
export const checkForUpdates = () => {
  return call<AppUpdateStatus>(
    TAURI_COMMAND.CHECK_FOR_UPDATES,
    "commands:labels.checkForUpdates",
  );
};

/**
 * Downloads and verifies the update package; progress comes through `update://progress`.
 */
export const downloadUpdate = (version: string) => {
  return call<UpdateMetadata>(
    TAURI_COMMAND.DOWNLOAD_UPDATE,
    "commands:labels.downloadUpdate",
    { version },
  );
};

/**
 * Installs the downloaded update. The Tauri updater restarts / quits the app as the platform
 * needs.
 */
export const installUpdate = (version: string) => {
  return call<void>(
    TAURI_COMMAND.INSTALL_UPDATE,
    "commands:labels.installUpdate",
    { version },
  );
};

/**
 * Skips the version found.
 */
export const skipUpdateVersion = (version: string) => {
  return call<AppUpdateStatus>(
    TAURI_COMMAND.SKIP_UPDATE_VERSION,
    "commands:labels.skipUpdateVersion",
    { version },
  );
};
