import { Input, type InputProps, type InputRef } from "antd";
import type {
  ChangeEvent,
  CompositionEvent,
  FC,
  KeyboardEvent,
  PointerEvent,
  ReactNode,
} from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import KeyHint from "@/components/KeyHint";
import { prepareClipboardWindowEditableFocus } from "@/hooks/useClipboardWindowEditableFocus";
import { cn } from "@/utils/cn";
import { isWinClipboardWindow } from "@/utils/is";
import { replaceInputValue } from "@/utils/typeToSearch";

/** With several chips the prefix shrinks (chip labels truncate) before the typed text loses room. */
const SEARCH_INPUT_CLASS_NAMES = {
  input: "min-w-12",
  prefix: "min-w-0 shrink",
};

interface SearchInputProps extends Omit<InputProps, "prefix"> {
  /** Filter chips and filter button shown after the search icon. */
  filters?: ReactNode;
  /** Backspace in an empty field; returns true when it removed something. */
  onBackspaceEmpty?: () => boolean;
  blurToken?: number;
  clearToken?: number;
  focusToken?: number;
  /**
   * Focuses the box without looking focused (macOS shelf), so the first typed key already reaches
   * a text field and macOS can compose dead keys, ⌥ characters and IME text. A click or ⌘F makes
   * the focus visible again.
   */
  quietFocusToken?: number;
  /**
   * Text typed while the window is not focusable (Windows shelf type-to-search).
   * Mirrored into the uncontrolled input so the user sees what they type.
   */
  typedValue?: string;
}

/**
 * Search input with a shortcut hint, focused with ⌘F / Ctrl+F.
 * During IME composition (pinyin / Japanese) onChange is held back and sent once on
 * compositionend,
 * so the debounce / controlled logic above never sees half-composed text.
 */
const SearchInput: FC<SearchInputProps> = (props) => {
  const {
    blurToken = 0,
    clearToken = 0,
    focusToken = 0,
    quietFocusToken = 0,
    typedValue,
    className,
    onChange,
    onCompositionStart,
    onCompositionEnd,
    filters,
    onBackspaceEmpty,
    onKeyDown,
    onPointerDown,
    ...rest
  } = props;

  const inputRef = useRef<InputRef>(null);
  const composingRef = useRef(false);
  const [quiet, setQuiet] = useState(false);

  /**
   * Focuses the search box and selects its text, so typing replaces it.
   */
  const focusSearch = useCallback(async () => {
    if (!inputRef.current) return;

    setQuiet(false);
    await prepareClipboardWindowEditableFocus();
    inputRef.current?.focus({ cursor: "all" });
  }, []);

  useEffect(() => {
    if (typedValue === void 0) return;

    const input = inputRef.current?.input;
    if (!input || input.value === typedValue) return;

    // Windows keeps the plain DOM write it was checked with.
    if (isWinClipboardWindow()) {
      input.value = typedValue;

      return;
    }

    replaceInputValue(input, typedValue);
  }, [typedValue]);

  useEffect(() => {
    if (quietFocusToken <= 0) return;

    const frame = requestAnimationFrame(() => {
      const input = inputRef.current?.input;
      if (!input || document.activeElement === input) return;

      setQuiet(true);
      inputRef.current?.focus({ cursor: "end" });
    });

    return () => {
      cancelAnimationFrame(frame);
    };
  }, [quietFocusToken]);

  useEffect(() => {
    if (blurToken <= 0) return;

    inputRef.current?.blur();
  }, [blurToken]);

  useEffect(() => {
    if (focusToken <= 0) return;

    const frame = requestAnimationFrame(() => {
      void focusSearch();
    });

    return () => {
      cancelAnimationFrame(frame);
    };
  }, [focusToken, focusSearch]);

  const handleChange = (event: ChangeEvent<HTMLInputElement>) => {
    if (composingRef.current) return;

    onChange?.(event);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    onKeyDown?.(event);
    if (event.nativeEvent.isComposing) return;
    if (event.key !== "Backspace" || event.currentTarget.value !== "") return;
    // ⌘ / Ctrl / ⌥ + Backspace are shelf commands (delete the selected item), not chip removal.
    if (event.metaKey || event.ctrlKey || event.altKey) return;

    if (onBackspaceEmpty?.()) event.preventDefault();
  };

  const handlePointerDown = (event: PointerEvent<HTMLInputElement>) => {
    setQuiet(false);

    onPointerDown?.(event);
  };

  const handleCompositionStart = (
    event: CompositionEvent<HTMLInputElement>,
  ) => {
    composingRef.current = true;

    onCompositionStart?.(event);
  };

  const handleCompositionEnd = (event: CompositionEvent<HTMLInputElement>) => {
    composingRef.current = false;

    onCompositionEnd?.(event);
    // When composition ends the browser already sent the last input, which was blocked above:
    // send it once here.
    onChange?.(event as unknown as ChangeEvent<HTMLInputElement>);
  };

  return (
    <Input
      autoCapitalize="off"
      autoCorrect="off"
      className={cn(className, { "shelf-search-quiet": quiet })}
      classNames={SEARCH_INPUT_CLASS_NAMES}
      data-allow-global-keyboard="true"
      key={clearToken}
      onChange={handleChange}
      onCompositionEnd={handleCompositionEnd}
      onCompositionStart={handleCompositionStart}
      onKeyDown={handleKeyDown}
      onPointerDown={handlePointerDown}
      prefix={
        <span className="inline-flex min-w-0 items-center gap-1">
          <KeyHint
            hintKey="F"
            iconName="i-lucide:search"
            onKeyPress={focusSearch}
          />
          {filters}
        </span>
      }
      ref={inputRef}
      spellCheck={false}
      {...rest}
    />
  );
};

export default SearchInput;
