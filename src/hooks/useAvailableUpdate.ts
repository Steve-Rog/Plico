import { useState } from "react";
import {
  type AvailableUpdate,
  getAvailableUpdate,
  getUpdateProgress,
  type UpdateProgress,
} from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriSnapshot } from "./useTauriSnapshot";

/**
 * The newer release found by the daily update check, followed through `update://available`
 * (a `null` payload clears it, e.g. when the check is turned off). The listener is in place
 * before the first read, so a change between the two is never missed.
 */
export const useAvailableUpdate = () => {
  const [update, setUpdate] = useState<AvailableUpdate | null>(null);
  useTauriSnapshot(
    TAURI_EVENT.UPDATE_AVAILABLE,
    getAvailableUpdate,
    setUpdate,
    {
      waitForListener: true,
    },
  );

  return update;
};

/**
 * Follows self-update progress, including when a window opens mid-install.
 */
export const useUpdateProgress = () => {
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  useTauriSnapshot(
    TAURI_EVENT.UPDATE_PROGRESS,
    getUpdateProgress,
    setProgress,
    {
      waitForListener: true,
    },
  );

  return progress;
};
