import { useMount, useUnmount } from "ahooks";
import { useRef, useState } from "react";
import { lanPairCancel, lanPairOpen } from "@/commands";
import type { PairingState } from "@/types/lan";
import {
  needsPairingCancel,
  type PairingSession,
  updatePairingSession,
} from "./pairingPresentation";

type PairingCommand = () => Promise<PairingState>;

// A Devices section can remount while its predecessor still owns the Rust pairing window.
let previousClose: Promise<void> | null = null;

/** Owns the dialog and releases its Rust pairing window on dismissal or section exit. */
export function useLanPairing(showError: (error: unknown) => void) {
  const [session, setSession] = useState<PairingSession | null>(null);
  const [pending, setPending] = useState(false);
  const [closing, setClosing] = useState(false);
  const mounted = useRef(true);
  const active = useRef(false);
  const receiving = useRef(false);
  const closingRef = useRef(false);
  const snapshot = useRef<PairingState | null>(null);
  const eventRevision = useRef(0);
  const action = useRef<Promise<void> | null>(null);

  function applySnapshot(next: PairingState) {
    snapshot.current = next;
    if (!active.current) return;

    if (next.state === "closed") {
      active.current = false;
      receiving.current = false;
      setSession(null);
      return;
    }

    const now = Date.now();
    setSession((previous) => {
      return updatePairingSession(previous, next, now);
    });
  }

  function receiveSnapshot(next: PairingState) {
    if (!receiving.current) return;

    eventRevision.current += 1;
    applySnapshot(next);
  }

  /** An event delivered during the invoke is newer than its reply snapshot. */
  async function invokeCommand(invoke: PairingCommand) {
    const revision = eventRevision.current;
    try {
      const next = await invoke();
      if (revision === eventRevision.current) applySnapshot(next);
    } catch (error) {
      if (!active.current) return;
      if (!snapshot.current) {
        active.current = false;
        receiving.current = false;
      }

      showError(error);
    } finally {
      action.current = null;
      if (mounted.current && !closingRef.current) setPending(false);
    }
  }

  function run(invoke: PairingCommand) {
    if (!active.current || action.current || closingRef.current) return;

    setPending(true);
    action.current = invokeCommand(invoke);
  }

  /** Opening again lets Rust reuse the remaining attempts or allocate a fresh window. */
  function open() {
    if (action.current || closingRef.current) return;
    if (!active.current) {
      snapshot.current = null;
      active.current = true;
    }

    const closingWindow = previousClose;
    run(async () => {
      await closingWindow;
      if (!active.current) return { state: "closed" };

      receiving.current = true;
      return lanPairOpen();
    });
  }

  /** Waits for any in-flight open before revoking admission. */
  async function releaseWindow() {
    try {
      await action.current;
      if (snapshot.current && needsPairingCancel(snapshot.current)) {
        await lanPairCancel();
      }
    } catch (error) {
      if (mounted.current) showError(error);
    } finally {
      closingRef.current = false;
      receiving.current = false;
      snapshot.current = null;
      if (mounted.current) {
        setClosing(false);
        setPending(false);
      }
    }
  }

  /** Dismisses immediately, then releases this section’s Rust pairing window. */
  function close() {
    if (!active.current) return;

    active.current = false;
    closingRef.current = true;
    if (mounted.current) {
      setSession(null);
      setClosing(true);
      setPending(true);
    }

    previousClose = releaseWindow();
  }

  useMount(() => {
    mounted.current = true;
    if (!active.current) setSession(null);
    setClosing(closingRef.current);
    setPending(action.current !== null || closingRef.current);
  });

  useUnmount(() => {
    mounted.current = false;
    close();
  });

  return { close, closing, open, pending, receiveSnapshot, run, session };
}
