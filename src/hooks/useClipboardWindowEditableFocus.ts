import { useEffect } from "react";
import { subscribe } from "valtio";
import { setClipboardWindowEditing } from "@/commands";
import { isShelfDialogOpen, shelfDialogState } from "@/stores/shelfDialog";
import { findEditableElement } from "@/utils/editableTarget";
import { isWinClipboardWindow } from "@/utils/is";

const EDITABLE_BLUR_RESTORE_DELAY_MS = 80;

export const prepareClipboardWindowEditableFocus = async () => {
  if (!isWinClipboardWindow()) return;

  await setClipboardWindowEditing(true);
};

/**
 * Lets the Windows shelf take focus while an input is active or a dialog is open, and makes it
 * not focusable again when both end. A dialog holds the focus even when its focused control is a
 * button (a color swatch, OK), so Enter / Esc reach it instead of the keyboard hook.
 */
export const useClipboardWindowEditableFocus = () => {
  useEffect(() => {
    if (!isWinClipboardWindow()) return;

    let editing = false;
    let restoreTimer = 0;

    const clearRestoreTimer = () => {
      if (restoreTimer === 0) return;

      window.clearTimeout(restoreTimer);
      restoreTimer = 0;
    };

    const setEditing = async (nextEditing: boolean) => {
      if (editing === nextEditing) return;

      editing = nextEditing;
      await setClipboardWindowEditing(nextEditing);
    };

    const activateEditableTarget = async (target: HTMLElement) => {
      clearRestoreTimer();
      await setEditing(true);

      if (!document.contains(target)) return;
      if (document.activeElement === target) return;
      if (findEditableElement(document.activeElement)) return;

      target.focus();
    };

    const handlePointerDown = (event: PointerEvent) => {
      const target = findEditableElement(event.target);
      if (!target) return;

      void activateEditableTarget(target);
    };

    const handleFocusIn = (event: FocusEvent) => {
      const target = findEditableElement(event.target);
      if (!target) return;

      clearRestoreTimer();
      void setEditing(true);
    };

    const scheduleRestore = () => {
      clearRestoreTimer();

      restoreTimer = window.setTimeout(() => {
        restoreTimer = 0;
        if (findEditableElement(document.activeElement)) return;
        if (isShelfDialogOpen()) return;

        void setEditing(false);
      }, EDITABLE_BLUR_RESTORE_DELAY_MS);
    };

    const handleDialogChange = () => {
      if (isShelfDialogOpen()) {
        clearRestoreTimer();
        void setEditing(true);

        return;
      }

      scheduleRestore();
    };

    /**
     * Hidden: editing ends. Shown again with a dialog still open: Rust made the shelf not
     * focusable on show, so editing is claimed again or the dialog would get no keys at all.
     */
    const handleVisibilityChange = () => {
      clearRestoreTimer();

      if (document.visibilityState !== "visible") {
        void setEditing(false);

        return;
      }

      if (!isShelfDialogOpen()) return;

      editing = false;
      void setEditing(true);
    };

    window.addEventListener("pointerdown", handlePointerDown, true);
    window.addEventListener("focusin", handleFocusIn, true);
    window.addEventListener("focusout", scheduleRestore, true);
    window.addEventListener("blur", scheduleRestore);
    document.addEventListener("visibilitychange", handleVisibilityChange);
    const unsubscribeDialogs = subscribe(shelfDialogState, handleDialogChange);

    return () => {
      unsubscribeDialogs();
      clearRestoreTimer();
      window.removeEventListener("pointerdown", handlePointerDown, true);
      window.removeEventListener("focusin", handleFocusIn, true);
      window.removeEventListener("focusout", scheduleRestore, true);
      window.removeEventListener("blur", scheduleRestore);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      void setClipboardWindowEditing(false);
    };
  }, []);
};
