import {
  type EventCallback,
  type EventName,
  listen,
} from "@tauri-apps/api/event";
import { useMount, useUnmount } from "ahooks";
import { useRef } from "react";
import type { TauriEventPayload, TauriEventPayloads } from "@/types/events";
import { log } from "@/utils/log";

/**
 * Subscribes to a Tauri event and unsubscribes when the component unmounts.
 * Events delivered after unmount are ignored.
 * The optional callback receives whether the subscription attempt succeeded.
 */
export function useTauriListen<K extends keyof TauriEventPayloads>(
  event: K,
  handler: EventCallback<TauriEventPayload<K>>,
  onReady?: (subscribed: boolean) => void,
): void;
export function useTauriListen(
  event: EventName,
  handler: EventCallback<unknown>,
  onReady?: (subscribed: boolean) => void,
): void;
export function useTauriListen<T>(
  event: EventName,
  handler: EventCallback<T>,
  onReady?: (subscribed: boolean) => void,
) {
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
        if (mountIdRef.current !== mountId) return;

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

    if (mountIdRef.current === mountId)
      onReady?.(unlistenRef.current !== void 0);
  });

  useUnmount(() => {
    mountIdRef.current += 1;
    unlistenRef.current?.();
    unlistenRef.current = void 0;
  });
}
