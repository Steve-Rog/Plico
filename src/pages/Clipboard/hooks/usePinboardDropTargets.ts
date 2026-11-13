import { useUnmount } from "ahooks";
import { type DragEvent, useRef, useState } from "react";
import { useSnapshot } from "valtio";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import { dragState } from "@/stores/dragState";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
import {
  type DragEndedPayload,
  type DragPoint,
  type DropTarget,
  dispatchCardDropped,
  dropTargetKey,
  findDropTarget,
} from "../dropTarget";

/** Length of the bounce played on a tab right after a card is dropped on it (global.scss). */
const DROP_LANDED_MS = 450;

/**
 * Drop feedback on the tab bar while a card is dragged: a dashed hint on every target, the target
 * under the pointer filled, a short bounce on the one that received the card.
 *
 * macOS: the native drag does not reach the page, so the pointer position comes from Rust
 * (`drag-out://moved` / `ended`). Windows: the OS drag loop blocks the main thread, so Rust events
 * only arrive after the drop; the tabs use the browser's own drag events instead, which also make
 * the cursor show "copy" instead of "not allowed".
 */
export const usePinboardDropTargets = () => {
  // Pinboard tab (or Preferiti) under a card being dragged; highlighted while the drag runs.
  const [dropHoverKey, setDropHoverKey] = useState<string | null>(null);
  // Target that just received a card: plays a short "landed" bounce.
  const [landedKey, setLandedKey] = useState<string | null>(null);
  const landedTimerRef = useRef<number | undefined>(void 0);
  const { itemId: dragItemId } = useSnapshot(dragState);
  const isDragging = dragItemId !== null;

  /**
   * Plays the short "landed" bounce on the tab a card was just dropped on.
   */
  const playLanded = (key: string) => {
    window.clearTimeout(landedTimerRef.current);
    setLandedKey(key);
    landedTimerRef.current = window.setTimeout(() => {
      setLandedKey(null);
    }, DROP_LANDED_MS);
  };

  useTauriListen<DragPoint>(TAURI_EVENT.DRAG_OUT_MOVED, (event) => {
    if (isWin) return;

    // A last move event can arrive after the drag ended; it must not light a tab up again.
    if (dragState.itemId === null) return;

    const { inside, x, y } = event.payload;

    setDropHoverKey(inside ? dropTargetKey(findDropTarget(x, y)) : null);
  });

  useTauriListen<DragEndedPayload>(TAURI_EVENT.DRAG_OUT_ENDED, (event) => {
    const { inside, x, y } = event.payload;

    dragState.itemId = null;
    setDropHoverKey(null);
    if (isWin) return;

    const landed = inside ? dropTargetKey(findDropTarget(x, y)) : null;
    if (landed) playLanded(landed);
  });

  useUnmount(() => {
    window.clearTimeout(landedTimerRef.current);
  });

  /**
   * Windows only: the browser drag handlers of one drop target. Empty on macOS.
   */
  const getDropHandlers = (target: DropTarget) => {
    if (!isWin) return {};

    const key = dropTargetKey(target) ?? "";

    const handleDragOver = (event: DragEvent<HTMLElement>) => {
      if (dragState.itemId === null) return;

      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
      setDropHoverKey(key);
    };

    const handleDragLeave = (event: DragEvent<HTMLElement>) => {
      const next = event.relatedTarget;
      if (next instanceof Node && event.currentTarget.contains(next)) return;

      setDropHoverKey((current) => {
        return current === key ? null : current;
      });
    };

    const handleDrop = (event: DragEvent<HTMLElement>) => {
      const { itemId } = dragState;
      if (itemId === null) return;

      event.preventDefault();
      setDropHoverKey(null);
      playLanded(key);
      dispatchCardDropped({ itemId, target });
    };

    return {
      onDragEnter: handleDragOver,
      onDragLeave: handleDragLeave,
      onDragOver: handleDragOver,
      onDrop: handleDrop,
    };
  };

  /**
   * CSS classes of a drop target: dashed hint while a card is dragged, filled when the pointer is
   * over it, a bounce right after the drop.
   */
  const getDropClasses = (key: string) => {
    return cn({
      "drop-hover": dropHoverKey === key,
      "drop-landed": landedKey === key,
      "drop-zone": isDragging && dropHoverKey !== key,
    });
  };

  return { getDropClasses, getDropHandlers };
};
