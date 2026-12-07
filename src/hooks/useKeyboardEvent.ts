import { useEventListener, useLatest } from "ahooks";
import { TAURI_EVENT } from "@/constants/events";
import { isShelfDialogOpen } from "@/stores/shelfDialog";
import { findEditableElement } from "@/utils/editableTarget";
import { isWinClipboardWindow } from "@/utils/is";
import { isCompositionKey } from "@/utils/typeToSearch";
import { useTauriListen } from "./useTauriListen";

type KeyboardEventType = "keydown" | "keyup";

const EDITABLE_GLOBAL_KEYBOARD_ATTRIBUTE = "data-allow-global-keyboard";
const EDITABLE_GLOBAL_KEYBOARD_SELECTOR = `[${EDITABLE_GLOBAL_KEYBOARD_ATTRIBUTE}="true"]`;
const EDITABLE_GLOBAL_HANDOFF_KEYS = new Set([
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "Control",
  "Enter",
  "Escape",
  "Tab",
]);

interface NavEventPayload {
  code?: string;
  type: KeyboardEventType;
  key: string;
  altKey?: boolean;
  ctrlKey?: boolean;
  repeat?: boolean;
  shiftKey?: boolean;
}

/**
 * Cross-platform keyboard event hook.
 *
 * macOS and focusable windows listen to browser keyboard events; the Windows shelf is not
 * focusable by default,
 * so its navigation keys usually come from the Rust low-level hook, while inputs keep native
 * browser input.
 */
export const useKeyboardEvent = (
  type: KeyboardEventType,
  handler: (event: KeyboardEvent) => void,
) => {
  const isWindowsClipboardWindow = isWinClipboardWindow();
  const handlerRef = useLatest(handler);

  const handleBrowserEvent = (event: KeyboardEvent) => {
    if (dialogOwnsKey(type)) return;

    if (isWindowsClipboardWindow) {
      const editableTarget = findEditableElement(event.target);
      if (editableTarget) {
        if (!shouldHandoffEditableKeyboard(editableTarget, event)) return;

        editableTarget.blur();
      }
    }

    handlerRef.current(event);
  };

  useEventListener(type, handleBrowserEvent);

  useTauriListen<NavEventPayload>(TAURI_EVENT.KEYBOARD_NAV, (event) => {
    if (!isWindowsClipboardWindow) return;
    if (dialogOwnsKey(type)) return;
    if (shouldUseNativeEditableKeyboard(document.activeElement)) return;

    const { type: payloadType, ...rest } = event.payload;

    if (payloadType !== type || !rest.key) return;

    handlerRef.current(
      new KeyboardEvent(payloadType, { cancelable: true, ...rest }),
    );
  });
};

/**
 * An open dialog owns every key down: Enter must not paste the selected card behind it, Space must
 * type a space, Esc must close the dialog only. Key ups still pass, so held-modifier and
 * Space-preview state is released.
 */
function dialogOwnsKey(type: KeyboardEventType) {
  return type === "keydown" && isShelfDialogOpen();
}

function shouldUseNativeEditableKeyboard(target: EventTarget | null) {
  return findEditableElement(target) !== null;
}

function shouldHandoffEditableKeyboard(
  target: HTMLElement,
  event: KeyboardEvent,
) {
  if (event.type !== "keydown") return false;
  // Enter / arrows that commit or pick an IME candidate stay in the field.
  if (isCompositionKey(event)) return false;
  if (!target.closest(EDITABLE_GLOBAL_KEYBOARD_SELECTOR)) return false;

  return EDITABLE_GLOBAL_HANDOFF_KEYS.has(event.key);
}
