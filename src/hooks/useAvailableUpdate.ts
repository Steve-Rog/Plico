import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useMount, useUnmount } from "ahooks";
import { useRef, useState } from "react";
import { type AvailableUpdate, getAvailableUpdate } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { log } from "@/utils/log";

/**
 * The newer release found by the daily update check, followed through `update://available`
 * (a `null` payload clears it, e.g. when the check is turned off). The listener is in place
 * before the first read, so a change between the two is never missed.
 */
export const useAvailableUpdate = () => {
  const [update, setUpdate] = useState<AvailableUpdate | null>(null);
  const unlistenRef = useRef<UnlistenFn | undefined>(void 0);
  /** An event is newer than the first read, which may still be on its way. */
  const eventSeenRef = useRef(false);

  useMount(async () => {
    try {
      unlistenRef.current = await listen<AvailableUpdate | null>(
        TAURI_EVENT.UPDATE_AVAILABLE,
        (event) => {
          eventSeenRef.current = true;
          setUpdate(event.payload);
        },
      );
    } catch (error) {
      log.error("Failed to listen to the update notice", error);
    }

    try {
      const initial = await getAvailableUpdate();
      if (eventSeenRef.current) return;

      setUpdate(initial);
    } catch {
      // `call` already reported the reason.
    }
  });

  useUnmount(() => {
    unlistenRef.current?.();
  });

  return update;
};
