import {
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { ClipboardItem } from "@/types/clipboard";
import { animationTiming } from "@/utils/motion";

/** How long the old cards stay drawn while a new view loads, before the skeleton. */
export const VIEW_SKELETON_DELAY_MS = 150;

interface ShownViewInput {
  getItem: (index: number) => ClipboardItem | null;
  /** False from a view change until its first page arrives (`loadedInitial`). */
  isReady: boolean;
  total: number;
}

interface ReadyView {
  getItem: (index: number) => ClipboardItem | null;
  total: number;
}

/** The cards to draw; `isHeld` while they belong to the previous view. */
export interface ShownView extends ReadyView {
  isHeld: boolean;
}

/**
 * The cards the list draws. While a new view loads, the last ready cards stay drawn for at most
 * `VIEW_SKELETON_DELAY_MS` from the moment the data stopped being ready (another change in that
 * window does not restart it), then null: the skeleton. Nothing to hold (first load, an empty
 * view before) → null at once. Only the drawing holds: selection, keys and actions keep reading
 * the live, empty data, so they cannot reach an old card.
 */
export const useShownView = (input: ShownViewInput): ShownView | null => {
  const { getItem, isReady, total } = input;
  const lastReadyRef = useRef<ReadyView | null>(null);
  const [, setReleaseCount] = useState(0);

  useLayoutEffect(() => {
    if (!isReady) return;

    lastReadyRef.current = total > 0 ? { getItem, total } : null;
  }, [getItem, isReady, total]);

  useEffect(() => {
    if (isReady || !lastReadyRef.current) return;

    const timer = setTimeout(() => {
      lastReadyRef.current = null;
      setReleaseCount((count) => {
        return count + 1;
      });
    }, VIEW_SKELETON_DELAY_MS);

    return () => {
      clearTimeout(timer);
    };
  }, [isReady]);

  if (isReady) return { getItem, isHeld: false, total };

  const held = lastReadyRef.current;
  if (!held) return null;

  return { getItem: held.getItem, isHeld: true, total: held.total };
};

/**
 * Fades the list root in (`fade`, linear) when a new view's first page arrives (`viewEpoch`).
 * `fadeKey` names the view without its search text: when only the search changed the cards do
 * not fade, and a null key (copy order, seeded with no wait) never fades. The first view does
 * not fade either: the cards are ready when the shelf opens.
 */
export const useViewFadeIn = (
  rootRef: RefObject<HTMLElement | null>,
  viewEpoch: number,
  fadeKey: string | null,
  enabled = true,
) => {
  /** The key of the last view; undefined before the first one. */
  const fadeKeyRef = useRef<string | null | undefined>(void 0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new view is the only trigger
  useLayoutEffect(() => {
    const previousKey = fadeKeyRef.current;
    fadeKeyRef.current = fadeKey;

    const root = rootRef.current;
    if (!root || !enabled || fadeKey === null || previousKey === void 0) return;
    if (previousKey === fadeKey) return;

    root.animate(
      [{ opacity: 0 }, { opacity: 1 }],
      animationTiming("fade", "linear"),
    );
  }, [viewEpoch]);
};
