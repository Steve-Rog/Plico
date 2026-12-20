import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useMount, useUnmount } from "ahooks";
import { useRef, useState } from "react";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import { log } from "@/utils/log";

/** After a show, how long before changes animate again: the window slide plus a margin, ms. */
const SHELF_SETTLE_MS = 400;

/**
 * Whether the shelf has been on screen long enough for changes to animate. False while hidden and
 * for `SHELF_SETTLE_MS` after a show, so the jump to the first card on opening is not animated.
 * A page that loads in a window already on screen settles the same way after mount.
 */
export const useShelfSettled = () => {
  const [isSettled, setIsSettled] = useState(false);
  const settleTimerRef = useRef<number | undefined>(void 0);
  const visibilityHandledRef = useRef(false);

  /**
   * Starts the wait after which the shelf counts as settled.
   */
  const settleLater = (onSettled?: () => void) => {
    visibilityHandledRef.current = true;
    setIsSettled(false);
    window.clearTimeout(settleTimerRef.current);
    settleTimerRef.current = window.setTimeout(() => {
      setIsSettled(true);
      onSettled?.();
    }, SHELF_SETTLE_MS);
  };

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    const { label, openingId, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    visibilityHandledRef.current = true;
    setIsSettled(false);
    window.clearTimeout(settleTimerRef.current);
    if (visible && openingId === void 0) settleLater();
  });

  /**
   * Uses startup visibility only when neither a show/hide event nor the native slide has
   * already supplied the state. A late read must leave the slide's release callback intact.
   */
  const settleIfShown = async () => {
    try {
      const visible = await getCurrentWebviewWindow().isVisible();
      if (visible && !visibilityHandledRef.current) settleLater();
    } catch (error) {
      log.warn("shelf visibility read failed", error);
    }
  };

  useMount(() => {
    void settleIfShown();
  });

  useUnmount(() => {
    visibilityHandledRef.current = true;
    window.clearTimeout(settleTimerRef.current);
  });

  return { isSettled, settleLater };
};
