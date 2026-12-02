/**
 * Self-update: the newer release found by the daily check, installing it, opening its page.
 */

import { TAURI_COMMAND } from "@/constants/commands";
import { call } from "./core";
import type { AvailableUpdate, UpdateProgress } from "./types";

/**
 * The newer release found by the last check, or `null`.
 */
export const getAvailableUpdate = () => {
  return call<AvailableUpdate | null>(
    TAURI_COMMAND.GET_AVAILABLE_UPDATE,
    "commands:labels.loadAvailableUpdate",
  );
};

/**
 * The progress of a running install, or `null` when none runs.
 */
export const getUpdateProgress = () => {
  return call<UpdateProgress | null>(
    TAURI_COMMAND.GET_UPDATE_PROGRESS,
    "commands:labels.loadAvailableUpdate",
  );
};

/**
 * Downloads, verifies and installs that update, then restarts Plico. Resolves only when the
 * install failed (the toast says why) or another install is already running.
 */
export const installAvailableUpdate = () => {
  return call<void>(
    TAURI_COMMAND.INSTALL_AVAILABLE_UPDATE,
    "commands:labels.installAvailableUpdate",
  );
};

/**
 * Opens the release page of that update in the browser. Rust picks the URL.
 */
export const openAvailableUpdate = () => {
  return call<void>(
    TAURI_COMMAND.OPEN_AVAILABLE_UPDATE,
    "commands:labels.openAvailableUpdate",
  );
};
