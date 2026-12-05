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
  // Moves on every mount and unmount: a `listen` that resolves under an older value belongs to a
  // mount that is gone (also when the same component mounts again with its refs kept).
  const mountIdRef = useRef(0);
  const handlerRef = useRef(handler);
  handlerRef.current = handler;

  useMount(async () => {
    mountIdRef.current += 1;
    const mountId = mountIdRef.current;

    try {
      const unlisten = await listen<T>(event, (payload) => {
        handlerRef.current(payload);
      });

      // Unmounted while `listen` was pending: nothing would remove the listener later.
      if (mountIdRef.current !== mountId) {
        unlisten();
        return;
      }

      unlistenRef.current = unlisten;
    } catch (error) {
      log.error(`Failed to listen tauri event: ${event}`, error);
    }
  });

  useUnmount(() => {
    mountIdRef.current += 1;
    unlistenRef.current?.();
    unlistenRef.current = void 0;
  });
};
