import { useSnapshot } from "valtio";

import { windowLifecycleState } from "@/stores/windowLifecycle";

/**
 * Reads the current WebView's lifecycle mirror (phase / visibility / generation).
 * Freeze and destroy gates read the current window state from here.
 */
export const useWindowLifecycle = () => {
  return useSnapshot(windowLifecycleState);
};
