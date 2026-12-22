import { useUnmount } from "ahooks";
import { useEffect, useRef, useState } from "react";
import { listClipboardItemFormats, previewClipboardItemAs } from "@/commands";
import { toAppError } from "@/commands/core";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import { shelfWindowState } from "@/stores/shelfWindow";
import type {
  ClipboardItem,
  PasteFormat,
  PasteFormatChoice,
} from "@/types/clipboard";
import { SHELF_CLEAR_AFTER_HIDE_MS } from "@/utils/motion";
import { type CardFlip, resolveFlipKey, stepFormat } from "../lib/cardFlip";

interface UseCardFlipOptions {
  /** The highlighted card; the turned card goes back when it is no longer this one. */
  activeItemId: string | null;
  hasMultiSelection: boolean;
  pasteAs: (ids: string[], format: PasteFormat) => Promise<unknown>;
}

/**
 * ⌥ / Alt with Enter or ←/→ turns the highlighted card to show what "Paste as" would paste: ←/→ go through the
 * formats, Enter pastes the one shown, Esc goes back. One card at a time. Pasting never waits for
 * the text shown: Rust converts again.
 */
export const useCardFlip = (options: UseCardFlipOptions) => {
  const { activeItemId, hasMultiSelection, pasteAs } = options;
  const [flip, setFlip] = useState<CardFlip | null>(null);
  /** Same as `flip`, for keys that come before the next render. */
  const flipRef = useRef<CardFlip | null>(null);
  /** The card turned or about to turn: its formats are still being read. */
  const targetIdRef = useRef<string | null>(null);
  /** Goes up with every request: an answer to an older one is dropped. */
  const requestRef = useRef(0);
  const hideTimerRef = useRef<number | undefined>(void 0);

  const update = (next: CardFlip | null) => {
    flipRef.current = next;
    setFlip(next);
  };

  const close = () => {
    requestRef.current += 1;
    targetIdRef.current = null;
    if (flipRef.current) update(null);
  };

  /**
   * Turns the card at once and fills in the text when Rust has converted it.
   */
  const show = async (
    itemId: string,
    formats: PasteFormatChoice[],
    index: number,
    direction: -1 | 1,
    isMasked: boolean,
  ) => {
    const choice = formats[index];
    if (!choice) return;

    requestRef.current += 1;
    const request = requestRef.current;
    const next: CardFlip = {
      direction,
      formats,
      index,
      isMasked,
      itemId,
      problem: null,
      text: null,
      turn: request,
    };
    update(next);
    if (isMasked) return;

    try {
      const text = await previewClipboardItemAs(itemId, choice.format);
      if (request === requestRef.current) update({ ...next, text });
    } catch (error) {
      if (request === requestRef.current)
        update({ ...next, problem: toAppError(error).message });
    }
  };

  /**
   * Turns `item` to the format pasted with last, or its first one; nothing when none applies.
   */
  const open = async (
    item: ClipboardItem,
    direction: -1 | 1,
    isMasked: boolean,
  ) => {
    requestRef.current += 1;
    const request = requestRef.current;
    targetIdRef.current = item.id;

    try {
      const formats = await listClipboardItemFormats(item.id);
      if (request !== requestRef.current) return;

      if (formats.length === 0) {
        close();
        return;
      }

      const last = formats.findIndex((choice) => {
        return choice.isLast;
      });
      await show(item.id, formats, Math.max(0, last), direction, isMasked);
    } catch {
      // `call` already reported the reason.
      if (request === requestRef.current) close();
    }
  };

  /**
   * Pastes the format shown. The card stays turned while the shelf slides away; a pinned shelf
   * stays, so there it turns back, and after a failed paste it waits as it is.
   */
  const paste = async () => {
    const current = flipRef.current;
    const choice = current?.formats[current.index];
    if (!current || !choice) return;

    try {
      await pasteAs([current.itemId], choice.format);
      if (shelfWindowState.pinned) close();
    } catch {
      // `call` already reported the reason.
    }
  };

  /**
   * Handles a key while a card is turned. False when the list must handle it as usual.
   */
  const handleKey = (event: KeyboardEvent) => {
    if (targetIdRef.current === null) return false;

    const action = resolveFlipKey(event);
    if (!action) return false;

    if (action.id === "leave") {
      close();
      return false;
    }

    event.preventDefault();
    const current = flipRef.current;

    if (action.id === "close") close();
    if (action.id === "paste") void paste();
    if (action.id === "step" && current && current.formats.length > 1) {
      const { formats, index, isMasked, itemId } = current;
      const { direction } = action;

      void show(
        itemId,
        formats,
        stepFormat(index, direction, formats.length),
        direction,
        isMasked,
      );
    }

    return true;
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: `close` only uses refs and a setter
  useEffect(() => {
    if (targetIdRef.current === null) return;
    if (targetIdRef.current !== activeItemId || hasMultiSelection) close();
  }, [activeItemId, hasMultiSelection]);

  // The next opening shows the cards as they are; while the shelf slides away nothing changes.
  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    window.clearTimeout(hideTimerRef.current);
    if (visible) {
      close();
      return;
    }

    hideTimerRef.current = window.setTimeout(close, SHELF_CLEAR_AFTER_HIDE_MS);
  });

  useUnmount(() => {
    window.clearTimeout(hideTimerRef.current);
    requestRef.current += 1;
  });

  return { flip, handleKey, open, paste };
};
