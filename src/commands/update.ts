/**
 * Update notice: the newer release found by the daily check, and opening its page.
 */

import { TAURI_COMMAND } from "@/constants/commands";
import { call } from "./core";
import type { AvailableUpdate } from "./types";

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
 * Opens the release page of that update in the browser. Rust picks the URL.
 */
export const openAvailableUpdate = () => {
  return call<void>(
    TAURI_COMMAND.OPEN_AVAILABLE_UPDATE,
    "commands:labels.openAvailableUpdate",
  );
};
