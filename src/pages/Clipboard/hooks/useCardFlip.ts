import { useEventListener, useUnmount } from "ahooks";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getClipboardItemText,
  getLinkQrSvg,
  listClipboardItemFormats,
  previewClipboardItemAs,
} from "@/commands";
import { toAppError } from "@/commands/core";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import { shelfWindowState } from "@/stores/shelfWindow";
import type { ClipboardItem, PasteFormat } from "@/types/clipboard";
import { isWinClipboardWindow } from "@/utils/is";
import { SHELF_CLEAR_AFTER_HIDE_MS } from "@/utils/motion";
import {
  type CardFlip,
  type FlipSecret,
  type FlipSide,
  fitsQrCode,
  QR_SIDE,
  resolveFlipKey,
  stepFormat,
} from "../lib/cardFlip";

interface UseCardFlipOptions {
  /** The highlighted card; the turned card goes back when it is no longer this one. */
  activeItemId: string | null;
  hasMultiSelection: boolean;
  pasteAs: (ids: string[], format: PasteFormat) => Promise<unknown>;
  /** Pastes the QR code of a link as an image. */
  pasteQr: (id: string) => Promise<unknown>;
}

/**
 * ⌥ / Alt with Enter or ←/→ turns the highlighted card to show what "Paste as" would paste: ←/→ go through the
 * formats, Enter pastes the one shown, Esc goes back. One card at a time. Pasting never waits for
 * the text shown: Rust converts again. A secret stays covered unless the user was reading it when it
 * turned, or presses Space.
 */
export const useCardFlip = (options: UseCardFlipOptions) => {
  const { activeItemId, hasMultiSelection, pasteAs, pasteQr } = options;
  const { t } = useTranslation("clipboard");
  const [flip, setFlip] = useState<CardFlip | null>(null);
  /** Same as `flip`, for keys that come before the next render. */
  const flipRef = useRef<CardFlip | null>(null);
  /** The card turned or about to turn: its formats are still being read. */
  const targetIdRef = useRef<string | null>(null);
  /** Whether the text of that card is a secret, and uncovered. */
  const secretRef = useRef<FlipSecret>("none");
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
    secretRef.current = "none";
    if (flipRef.current) update(null);
  };

  /**
   * Turns the card at once and fills in the text when Rust has converted it. `turn` keeps the card
   * as it is, to uncover the side already shown.
   */
  const show = async (
    itemId: string,
    formats: FlipSide[],
    index: number,
    direction: -1 | 1,
    turn?: number,
  ) => {
    const choice = formats[index];
    if (!choice) return;

    requestRef.current += 1;
    const request = requestRef.current;
    const next: CardFlip = {
      direction,
      formats,
      index,
      itemId,
      problem: null,
      secret: secretRef.current,
      text: null,
      turn: turn ?? request,
    };
    update(next);
    if (next.secret === "covered") return;

    try {
      const text =
        choice.format === QR_SIDE
          ? await getClipboardItemText(itemId)
          : await previewClipboardItemAs(
              itemId,
              choice.format,
              next.secret === "shown",
            );
      if (request !== requestRef.current) return;

      if (choice.format !== QR_SIDE) {
        update({ ...next, text });
        return;
      }

      if (!fitsQrCode(text)) {
        update({ ...next, problem: t("card.qrTooLong") });
        return;
      }

      const svg = await getLinkQrSvg(text);
      if (request === requestRef.current) update({ ...next, text: svg });
    } catch (error) {
      if (request === requestRef.current)
        update({ ...next, problem: toAppError(error).message });
    }
  };

  /**
   * Turns `item` to the format pasted with last, or its first one; nothing when none applies. A
   * link has its QR code as the last side; `toQr` turns it there at once.
   */
  const open = async (
    item: ClipboardItem,
    direction: -1 | 1,
    secret: FlipSecret,
    toQr = false,
  ) => {
    requestRef.current += 1;
    const request = requestRef.current;
    targetIdRef.current = item.id;
    secretRef.current = secret;

    try {
      const formats: FlipSide[] = await listClipboardItemFormats(item.id);
      if (item.subKind === "url" && secret === "none")
        formats.push({ format: QR_SIDE, isLast: false, label: t("card.qr") });
      if (request !== requestRef.current) return;

      if (formats.length === 0) {
        close();
        return;
      }

      const last = toQr
        ? formats.length - 1
        : formats.findIndex((choice) => {
            return choice.isLast;
          });
      await show(item.id, formats, Math.max(0, last), direction);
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
    // No code on the card (the link is too long): nothing to paste, and the card says why.
    if (choice.format === QR_SIDE && current.problem) return;

    try {
      if (choice.format === QR_SIDE) await pasteQr(current.itemId);
      else await pasteAs([current.itemId], choice.format);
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

    const action = resolveFlipKey(event, secretRef.current);
    if (!action) return false;

    if (action.id === "leave") {
      close();
      return false;
    }

    event.preventDefault();
    const current = flipRef.current;

    if (action.id === "close") close();
    if (action.id === "paste") void paste();
    if (action.id === "reveal") {
      secretRef.current = "shown";
      if (current) {
        const { direction, formats, index, itemId, turn } = current;
        void show(itemId, formats, index, direction, turn);
      }
    }
    if (action.id === "step" && current && current.formats.length > 1) {
      const { formats, index, itemId } = current;
      const { direction } = action;

      void show(
        itemId,
        formats,
        stepFormat(index, direction, formats.length),
        direction,
      );
    }

    return true;
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: `close` only uses refs and a setter
  useEffect(() => {
    if (targetIdRef.current === null) return;
    if (targetIdRef.current !== activeItemId || hasMultiSelection) close();
  }, [activeItemId, hasMultiSelection]);

  // The Windows shelf never has the focus: there a blur says nothing.
  useEventListener(
    "blur",
    () => {
      if (secretRef.current === "shown" && !isWinClipboardWindow()) close();
    },
    { target: window },
  );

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
