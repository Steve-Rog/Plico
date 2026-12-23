/**
 * Tray panel: the capture pause, the panel's height and its buttons.
 */

import { invoke } from "@tauri-apps/api/core";
import { TAURI_COMMAND } from "@/constants/commands";
import { log } from "@/utils/log";
import { call } from "./core";
import type { CapturePause, PauseLength, TrayAction } from "./types";

export const getCapturePause = () => {
  return call<CapturePause>(
    TAURI_COMMAND.GET_CAPTURE_PAUSE,
    "commands:labels.capturePause",
  );
};

/**
 * Pauses capture for `length`, or resumes it with `null`.
 */
export const setCapturePause = (length: PauseLength | null) => {
  return call<void>(
    TAURI_COMMAND.SET_CAPTURE_PAUSE,
    "commands:labels.capturePause",
    { length },
  );
};

/**
 * Fits the window to the page. No toast on failure: the panel only keeps its last size.
 */
export const setTrayPanelHeight = async (height: number) => {
  try {
    await invoke<void>(TAURI_COMMAND.SET_TRAY_PANEL_HEIGHT, { height });
  } catch (error) {
    log.warn("set tray panel height failed", error);
  }
};

export const runTrayAction = (action: TrayAction) => {
  return call<void>(
    TAURI_COMMAND.RUN_TRAY_ACTION,
    "commands:labels.runTrayAction",
    { action },
  );
};
