import {
  type EventCallback,
  type EventName,
  listen,
} from "@tauri-apps/api/event";
import { useMount, useUnmount } from "ahooks";
import { useRef } from "react";
import { log } from "@/utils/log";

/**
 * Subscribes to a Tauri event and unsubscribes when the component unmounts.
 * The same as `listen(event, handler)` + cleanup, without the boilerplate.
 */
export const useTauriListen = <T>(
  event: EventName,
  handler: EventCallback<T>,
) => {
  const unlistenRef = useRef<(() => void) | undefined>(void 0);
  const disposedRef = useRef(false);
  const handlerRef = useRef(handler);
  handlerRef.current = handler;

  useMount(async () => {
    try {
      const unlisten = await listen<T>(event, (payload) => {
        handlerRef.current(payload);
      });

      // Unmounted while `listen` was pending: nothing would remove the listener later.
      if (disposedRef.current) {
        unlisten();
        return;
      }

      unlistenRef.current = unlisten;
    } catch (error) {
      log.error(`Failed to listen tauri event: ${event}`, error);
    }
  });

  useUnmount(() => {
    disposedRef.current = true;
    unlistenRef.current?.();
  });
};
