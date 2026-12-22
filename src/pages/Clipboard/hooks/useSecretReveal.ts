import { useEventListener, useUnmount } from "ahooks";
import { useEffect, useRef, useState } from "react";
import { readSensitiveClipboardItem } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { useTauriListen } from "@/hooks/useTauriListen";
import { isWinClipboardWindow } from "@/utils/is";
import { isSpaceKey } from "../lib/shelfKeymap";

interface UseSecretRevealOptions {
  /** The highlighted card; the secret is covered when it is no longer this one. */
  activeItemId: string | null;
}

interface RevealedSecret {
  itemId: string;
  text: string;
}

/**
 * Shows the text of one masked card while the user holds it: Space on the highlighted card, or its
 * eye button. The text is in the page only for that time: letting go, leaving the card or the
 * shelf, or closing the shelf drops it, and an answer that comes later is ignored.
 */
export const useSecretReveal = (options: UseSecretRevealOptions) => {
  const { activeItemId } = options;
  const [revealed, setRevealed] = useState<RevealedSecret | null>(null);
  /** The card held now, also before its text arrives. */
  const heldIdRef = useRef<string | null>(null);
  /** Goes up with every hold and release: an answer to an older one is dropped. */
  const requestRef = useRef(0);

  const cover = () => {
    requestRef.current += 1;
    heldIdRef.current = null;
    setRevealed(null);
  };

  const isHeld = (itemId: string) => {
    return heldIdRef.current === itemId;
  };

  const reveal = async (itemId: string) => {
    if (heldIdRef.current === itemId) return;

    cover();
    heldIdRef.current = itemId;
    const request = requestRef.current;

    try {
      const text = await readSensitiveClipboardItem(itemId);
      if (request === requestRef.current) setRevealed({ itemId, text });
    } catch {
      // `call` already reported the reason.
      if (request === requestRef.current) cover();
    }
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: `cover` only uses refs and a setter
  useEffect(() => {
    if (heldIdRef.current !== null && heldIdRef.current !== activeItemId)
      cover();
  }, [activeItemId]);

  useKeyboardEvent("keyup", (event) => {
    if (isSpaceKey(event)) cover();
  });

  // The button can be let go anywhere, also outside the window or by a system gesture.
  useEventListener("pointerup", cover, { target: window });
  useEventListener("pointercancel", cover, { target: window });

  // The Windows shelf never has the focus: there a blur says nothing.
  useEventListener(
    "blur",
    () => {
      if (!isWinClipboardWindow()) cover();
    },
    { target: window },
  );

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    if (event.payload.label === WINDOW_LABEL.CLIPBOARD) cover();
  });

  useUnmount(() => {
    requestRef.current += 1;
  });

  return { isHeld, reveal, revealed };
};
