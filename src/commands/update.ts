/**
 * Self-update: the newer release found by the daily check, installing it, opening its page.
 */

import { TAURI_COMMAND } from "@/constants/commands";
import i18n from "@/i18n";
import { settingsState } from "@/stores/settings";
import { getMessageApi } from "@/utils/feedback";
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
 * Asks GitHub for a newer release now ("Check now" in Preferences) and says what it found. A new
 * version also arrives through `update://available`, so the sidebar card shows it. Rust answers
 * `null` also when checks were turned off meanwhile: then there is nothing to say.
 */
export const checkForUpdate = async () => {
  const update = await call<AvailableUpdate | null>(
    TAURI_COMMAND.CHECK_FOR_UPDATE,
    "commands:labels.checkForUpdate",
  );

  if (update) {
    getMessageApi().info(
      i18n.t("commands:messages.updateAvailable", { version: update.version }),
    );
  } else if (settingsState.general.checkUpdates) {
    getMessageApi().success(i18n.t("commands:messages.upToDate"));
  }

  return update;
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
