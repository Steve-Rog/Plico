import { useMount, useUnmount } from "ahooks";
import { useRef } from "react";
import type { TauriEventPayloads } from "@/types/events";
import { useTauriListen } from "./useTauriListen";

/**
 * Reads a snapshot once and applies subsequent event payloads as they arrive.
 * An event wins over a pending startup read. Updater callers wait for registration
 * before reading so a change cannot fall between the command and subscription.
 */
export function useTauriSnapshot<K extends keyof TauriEventPayloads, T>(
  event: K,
  read: () => Promise<T>,
  apply: (
    snapshot: T | TauriEventPayloads[K],
    source: "initial" | "event",
  ) => void,
  options?: { waitForListener: true },
) {
  const eventSeenRef = useRef(false);
  const mountIdRef = useRef(0);
  const applyRef = useRef(apply);
  applyRef.current = apply;

  const readInitial = async () => {
    const mountId = mountIdRef.current;
    try {
      const initial = await read();
      if (mountIdRef.current !== mountId || eventSeenRef.current) return;

      applyRef.current(initial, "initial");
    } catch {
      // The command wrapper already reported the reason.
    }
  };

  useMount(() => {
    mountIdRef.current += 1;
    eventSeenRef.current = false;
  });

  useTauriListen(
    event,
    ({ payload }) => {
      eventSeenRef.current = true;
      applyRef.current(payload, "event");
    },
    options?.waitForListener ? readInitial : void 0,
  );

  useMount(() => {
    if (!options?.waitForListener) void readInitial();
  });

  useUnmount(() => {
    mountIdRef.current += 1;
  });
}
