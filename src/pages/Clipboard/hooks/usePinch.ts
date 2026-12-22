import { useLatest } from "ahooks";
import { useEffect } from "react";
import { pinchTarget } from "../lib/overview";

/** A pinch on a Windows touchpad ends when no wheel event came for this long, ms. */
const PINCH_IDLE_MS = 200;
/** Wheel px of a Windows pinch for a scale of e, as Chromium maps them for its own zoom. */
const PINCH_WHEEL_PX = 100;

/** WebKit's own event for trackpad gestures (macOS); not in the DOM types. */
interface GestureEvent extends UIEvent {
  /** Distance of the fingers over the one at the start. */
  scale: number;
}

/**
 * Trackpad pinches on the shelf, reported once each: WebKit's gesture events on macOS, wheel events
 * with Ctrl on Windows (Ctrl + mouse wheel sends the same ones).
 */
export const usePinch = (onPinch: (target: "cards" | "overview") => void) => {
  const onPinchRef = useLatest(onPinch);

  useEffect(() => {
    let isDone = false;
    let wheelTotal = 0;
    let idleTimer = 0;

    const report = (scale: number) => {
      if (isDone) return;

      const target = pinchTarget(scale);
      if (!target) return;

      isDone = true;
      onPinchRef.current(target);
    };

    const handleGestureStart = (event: Event) => {
      event.preventDefault();
      isDone = false;
    };

    const handleGestureChange = (event: Event) => {
      event.preventDefault();
      report((event as GestureEvent).scale);
    };

    const handleWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;

      // Also keeps the page from zooming.
      event.preventDefault();
      window.clearTimeout(idleTimer);
      idleTimer = window.setTimeout(() => {
        isDone = false;
        wheelTotal = 0;
      }, PINCH_IDLE_MS);

      wheelTotal += event.deltaY;
      report(Math.exp(-wheelTotal / PINCH_WHEEL_PX));
    };

    window.addEventListener("gesturestart", handleGestureStart);
    window.addEventListener("gesturechange", handleGestureChange);
    window.addEventListener("wheel", handleWheel, { passive: false });

    return () => {
      window.clearTimeout(idleTimer);
      window.removeEventListener("gesturestart", handleGestureStart);
      window.removeEventListener("gesturechange", handleGestureChange);
      window.removeEventListener("wheel", handleWheel);
    };
  }, [onPinchRef]);
};
