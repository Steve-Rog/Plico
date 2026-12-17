import { useSyncExternalStore } from "react";

const REDUCED_MOTION_QUERY = "(prefers-reduced-motion: reduce)";

/**
 * Follows changes of the system setting (Windows: Animation effects) while the window is open.
 */
const subscribe = (onChange: () => void) => {
  const query = window.matchMedia(REDUCED_MOTION_QUERY);
  query.addEventListener("change", onChange);

  return () => {
    query.removeEventListener("change", onChange);
  };
};

const getSnapshot = () => {
  return window.matchMedia(REDUCED_MOTION_QUERY).matches;
};

/**
 * Whether the system asks for less motion, re-rendering when the setting changes, so a change in
 * Windows or macOS applies without a restart.
 */
export const usePrefersReducedMotion = () => {
  return useSyncExternalStore(subscribe, getSnapshot);
};
