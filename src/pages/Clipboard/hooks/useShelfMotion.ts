import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useMount, useUnmount } from "ahooks";
import { type RefObject, useEffect, useRef } from "react";
import { log } from "@/utils/log";
import {
  prefersReducedMotion,
  SHELF_CARDS_ENTER_MS,
  SHELF_CLOSE_EASING,
  SHELF_CLOSE_MS,
  SHELF_FADE_MS,
  SHELF_OPEN_EASING,
  SHELF_OPEN_MS,
} from "@/utils/motion";

/** A frame of the panel: only opacity and transform move. */
type ShelfFrame = Keyframe & { opacity: number | string; transform: string };

// The slide moves only the transform: opacity below 1 on the panel changes how WebKit composites
// the cards' backdrop blur, and switching back at the end shows as a hitch. Below the window
// edge the panel is clipped anyway; the extra 48 px keep its drop shadow out of view too.
const SHOWN_FRAME: ShelfFrame = { opacity: 1, transform: "translateY(0)" };
const HIDDEN_FRAME: ShelfFrame = {
  opacity: 1,
  transform: "translateY(calc(100% + 48px))",
};
const FADED_FRAME: ShelfFrame = { opacity: 0, transform: "translateY(0)" };

/**
 * Right after a close the panel is still ordering out: pointer or focus events that close to it
 * are leftovers of the close, not a sign that the shelf is back on screen.
 */
const REVEAL_GUARD_MS = 300;

/**
 * Longest wait for the drawn frames after an open; past it the slide starts anyway, so a
 * paused frame loop cannot keep the shelf hidden.
 */
const FIRST_FRAME_TIMEOUT_MS = 150;

/**
 * Slide of the shelf panel on open and close (macOS, where the glass is drawn by the page).
 *
 * The close leaves the panel in its hidden frame (`fill: forwards`), so the first frame the
 * window shows on the next open is already the right one. Each new animation starts from the
 * frame on screen, so an open during the close turns the panel around without a jump.
 * If the open event is lost while the panel is hidden, the first focus, pointer or key event
 * brings it back: the shelf never stays invisible on screen.
 *
 * `slides` is false where the window itself moves (Windows, whose acrylic belongs to the window):
 * then only the cards enter.
 */
export const useShelfMotion = (
  panelRef: RefObject<HTMLDivElement | null>,
  slides: boolean,
) => {
  const animationRef = useRef<Animation | null>(null);
  const animatedPanelRef = useRef<HTMLElement | null>(null);
  const openingRef = useRef(false);
  const hiddenAtRef = useRef<number | null>(null);
  const enteringTimerRef = useRef<number | undefined>(void 0);
  const firstFrameRef = useRef(0);
  const firstFrameTimerRef = useRef<number | undefined>(void 0);
  const slidesRef = useRef(slides);
  slidesRef.current = slides;

  /**
   * The panel's frame on screen right now, mid-animation included. A panel element this hook has
   * never animated (the layout switched to the shelf) counts as hidden: it is about to appear.
   */
  const readFrame = (panel: HTMLElement): ShelfFrame => {
    if (animatedPanelRef.current !== panel) {
      return HIDDEN_FRAME;
    }

    const style = getComputedStyle(panel);

    return {
      opacity: style.opacity,
      transform: style.transform === "none" ? "translateY(0)" : style.transform,
    };
  };

  /**
   * Where a fade-in starts: a panel parked below the window edge counts as fully transparent.
   */
  const fadeStartOpacity = (frame: ShelfFrame) => {
    return frame.transform === SHOWN_FRAME.transform ? frame.opacity : 0;
  };

  /**
   * Runs `keyframes` on the panel, replacing the running animation.
   */
  const animatePanel = (
    panel: HTMLElement,
    keyframes: Keyframe[],
    options: KeyframeAnimationOptions,
  ) => {
    animationRef.current?.cancel();
    animatedPanelRef.current = panel;

    const animation = panel.animate(keyframes, options);
    animationRef.current = animation;

    return animation;
  };

  /**
   * Lets the cards of a just-opened shelf enter one after another (`.shelf-entering`).
   */
  const playCardsEntrance = (panel: HTMLElement) => {
    window.clearTimeout(enteringTimerRef.current);
    if (prefersReducedMotion()) return;

    panel.classList.add("shelf-entering");
    enteringTimerRef.current = window.setTimeout(() => {
      panel.classList.remove("shelf-entering");
    }, SHELF_CARDS_ENTER_MS);
  };

  const cancelPendingStart = () => {
    window.cancelAnimationFrame(firstFrameRef.current);
    window.clearTimeout(firstFrameTimerRef.current);
  };

  /**
   * Slides the panel in from the frame on screen and lets the cards enter.
   */
  const slideIn = () => {
    cancelPendingStart();

    const panel = panelRef.current;
    hiddenAtRef.current = null;
    if (!panel) return;

    playCardsEntrance(panel);

    if (!slidesRef.current) return;

    const reduced = prefersReducedMotion();
    const from = readFrame(panel);
    const animation = animatePanel(
      panel,
      reduced
        ? [{ opacity: fadeStartOpacity(from) }, { opacity: 1 }]
        : [from, SHOWN_FRAME],
      {
        duration: reduced ? SHELF_FADE_MS : SHELF_OPEN_MS,
        easing: reduced ? "ease-out" : SHELF_OPEN_EASING,
      },
    );
    panel.style.pointerEvents = "";
    animation.onfinish = () => {
      if (animationRef.current !== animation) return;

      animationRef.current = null;
    };
  };

  /**
   * Opens the shelf. A window just ordered in draws its first frames late and unevenly (40-90 ms
   * measured on macOS), so the slide starts on the second drawn frame, when frames come
   * regularly, or after a short timeout at the latest.
   */
  const open = () => {
    if (openingRef.current) return;

    openingRef.current = true;
    cancelPendingStart();
    firstFrameRef.current = window.requestAnimationFrame(() => {
      firstFrameRef.current = window.requestAnimationFrame(slideIn);
    });
    firstFrameTimerRef.current = window.setTimeout(
      slideIn,
      FIRST_FRAME_TIMEOUT_MS,
    );
  };

  /**
   * Closes the shelf: the panel slides down and stays in its hidden frame until the next open.
   * It ignores the pointer meanwhile, so a click cannot land on a card that is leaving.
   */
  const close = () => {
    openingRef.current = false;
    cancelPendingStart();
    window.clearTimeout(enteringTimerRef.current);

    const panel = panelRef.current;
    if (!panel) return;

    panel.classList.remove("shelf-entering");

    if (!slidesRef.current) return;

    const reduced = prefersReducedMotion();
    const duration = reduced ? SHELF_FADE_MS : SHELF_CLOSE_MS;
    // Armed from the planned end: a page paused before `onfinish` still gets the safety net.
    hiddenAtRef.current = performance.now() + duration;
    panel.style.pointerEvents = "none";
    animatePanel(
      panel,
      [readFrame(panel), reduced ? FADED_FRAME : HIDDEN_FRAME],
      {
        duration,
        easing: reduced ? "ease-in" : SHELF_CLOSE_EASING,
        fill: "forwards",
      },
    );
  };

  /**
   * Safety net for a lost open event: the panel is hidden but the window is in use again.
   */
  const revealIfStuck = () => {
    const hiddenAt = hiddenAtRef.current;
    if (hiddenAt === null || performance.now() - hiddenAt < REVEAL_GUARD_MS) {
      return;
    }

    open();
  };

  const revealIfStuckRef = useRef(revealIfStuck);
  revealIfStuckRef.current = revealIfStuck;

  useEffect(() => {
    const handleActivity = () => {
      revealIfStuckRef.current();
    };

    const handleVisibilityChange = () => {
      if (document.visibilityState !== "visible") return;

      revealIfStuckRef.current();
    };

    window.addEventListener("focus", handleActivity);
    window.addEventListener("pointermove", handleActivity, true);
    window.addEventListener("pointerdown", handleActivity, true);
    window.addEventListener("keydown", handleActivity, true);
    document.addEventListener("visibilitychange", handleVisibilityChange);

    return () => {
      window.removeEventListener("focus", handleActivity);
      window.removeEventListener("pointermove", handleActivity, true);
      window.removeEventListener("pointerdown", handleActivity, true);
      window.removeEventListener("keydown", handleActivity, true);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, []);

  useMount(async () => {
    // The window normally starts hidden: park the panel in its hidden frame so the first open
    // slides in too. If it is already on screen (a reload while shown), open it right away.
    const panel = panelRef.current;
    if (!panel || !slidesRef.current) return;

    animatePanel(panel, [HIDDEN_FRAME, HIDDEN_FRAME], {
      duration: 0,
      fill: "forwards",
    });
    hiddenAtRef.current = performance.now() - REVEAL_GUARD_MS;

    try {
      if (await getCurrentWebviewWindow().isVisible()) {
        open();
      }
    } catch (error) {
      log.warn("Failed to read the shelf visibility", error);
      open();
    }
  });

  useUnmount(() => {
    cancelPendingStart();
    window.clearTimeout(enteringTimerRef.current);
  });

  return { close, open };
};
