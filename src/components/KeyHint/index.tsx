import { useEventListener, useUnmount } from "ahooks";
import { type FC, type ReactNode, useRef, useState } from "react";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { cn } from "@/utils/cn";
import { isMac, isWinClipboardWindow } from "@/utils/is";

interface KeyHintProps {
  /**
   * Custom class name of the badge.
   */
  className?: string;
  /**
   * UnoCSS icon class shown by default (e.g. "i-lets-icons:pin"); when set it wins over children,
   * default size text-base; add another size to the class name (e.g. "i-lets-icons:pin text-xl").
   */
  iconName?: string;
  /**
   * Content rendered by default (usually an icon) while the modifier is up; ignored with iconName.
   */
  children?: ReactNode;
  /**
   * The key label shown while the modifier is down (usually one letter, e.g. "F"), also the main
   * key of the combo; "" (an action the user left without a key) shows no badge and binds nothing.
   */
  hintKey: string;
  /**
   * `cover` (default): the badge replaces the content while the modifier is down. `corner`: a
   * round badge on the bottom-right corner, the content stays visible (shelf card app icons).
   */
  placement?: "cover" | "corner";
  /**
   * Fires on the full combo (macOS: ⌘+key / Windows: Ctrl+key); the event is preventDefault-ed.
   */
  onKeyPress?: (event: KeyboardEvent) => void;
}

/**
 * Generic shortcut hint wrapper: renders `children` (an icon, ...) by default; while the user
 * holds the modifier a small badge shows `hintKey`, over the content or on its corner
 * (`placement`). The full combo (macOS: ⌘+key / Windows: Ctrl+key) calls `onKeyPress`, so
 * callers need no `useKeyPress` of their own.
 */
const KeyHint: FC<KeyHintProps> = (props) => {
  const {
    hintKey,
    onKeyPress,
    iconName,
    children,
    className,
    placement = "cover",
  } = props;
  const isCorner = placement === "corner";

  const [active, setActive] = useState(false);
  const isWindowsClipboardWindow = isWinClipboardWindow();
  const modifierPressedRef = useRef(false);
  const blurResetTimerRef = useRef(0);

  const clearBlurResetTimer = () => {
    if (blurResetTimerRef.current === 0) return;

    window.clearTimeout(blurResetTimerRef.current);
    blurResetTimerRef.current = 0;
  };

  /**
   * Shows the shortcut hint while the modifier is down; the full combo fires the callback.
   */
  const handleKeyDown = (event: KeyboardEvent) => {
    const isModifierPressed = isMac ? event.metaKey : event.ctrlKey;

    if (!isModifierPressed || !hintKey) return;

    modifierPressedRef.current = true;
    clearBlurResetTimer();
    setActive(true);

    if (event.key.toLowerCase() !== hintKey.toLowerCase()) return;

    event.preventDefault();

    onKeyPress?.(event);
  };

  /**
   * Hides the hint only once the modifier is really up, so holding Ctrl/⌘ and typing a letter
   * does not flicker.
   */
  const handleKeyUp = (event: KeyboardEvent) => {
    const isModifierPressed = isMac ? event.metaKey : event.ctrlKey;

    if (isModifierPressed) return;

    modifierPressedRef.current = false;
    clearBlurResetTimer();
    setActive(false);
  };

  const handleBlur = () => {
    if (!isWindowsClipboardWindow) {
      modifierPressedRef.current = false;
      clearBlurResetTimer();
      setActive(false);

      return;
    }

    if (modifierPressedRef.current) return;

    blurResetTimerRef.current = window.setTimeout(() => {
      blurResetTimerRef.current = 0;
      if (modifierPressedRef.current) return;

      setActive(false);
    });
  };

  useKeyboardEvent("keydown", handleKeyDown);

  useKeyboardEvent("keyup", handleKeyUp);

  useEventListener("blur", handleBlur, { target: window });

  useUnmount(() => {
    clearBlurResetTimer();
  });

  return (
    <div className="relative">
      <div
        className={cn("flex items-center justify-center", {
          "opacity-0": active && !isCorner,
        })}
      >
        {iconName ? <i className={cn("text-base", iconName)} /> : children}
      </div>

      <span
        className={cn(
          "absolute inline-flex items-center justify-center font-bold font-mono text-xs",
          {
            "-right-1 -bottom-1 size-5 rounded-full transition-opacity duration-$motion-press motion-reduce:transition-none":
              isCorner,
            "-translate-1/2 top-1/2 left-1/2 size-4 rounded-1 bg-ant-bg-spotlight text-ant-light-solid":
              !isCorner,
            "opacity-0": !active,
          },
          className,
        )}
      >
        {hintKey.toUpperCase()}
      </span>
    </div>
  );
};

export default KeyHint;
