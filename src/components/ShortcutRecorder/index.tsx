import { Input, type InputRef } from "antd";
import { AnimatePresence, motion } from "motion/react";
import {
  type FC,
  type KeyboardEvent,
  type MouseEvent,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import { resumeGlobalShortcuts, suspendGlobalShortcuts } from "@/commands";
import Keycaps from "@/components/Keycaps";
import { cn } from "@/utils/cn";
import { getMessageApi } from "@/utils/feedback";
import { log } from "@/utils/log";
import { motionTransition } from "@/utils/motion";
import {
  buildShortcutFromEvent,
  buildShortcutPreviewFromEvent,
  findShortcutConflict,
  formatRecordedShortcut,
  getShortcutKeyDisplays,
  isRecordableShortcut,
  resolveShortcutEventKey,
  type ShortcutRecorderConflict,
} from "@/utils/shortcut";

interface ShortcutRecorderProps {
  className?: string;
  conflicts?: readonly ShortcutRecorderConflict[];
  disabled?: boolean;
  /** Id of the element naming the field for screen readers (`aria-labelledby`). */
  labelId?: string;
  onChange?: (value: string) => void | Promise<void>;
  placeholder?: string;
  value?: string;
}

/**
 * Generic shortcut recorder: shows the keys, and a click turns it into a field waiting for new ones;
 * the outer container catches keyboard events, the Input only shows the result and the focus
 * state.
 */
const ShortcutRecorder: FC<ShortcutRecorderProps> = (props) => {
  const {
    className,
    conflicts = [],
    disabled = false,
    labelId,
    onChange,
    placeholder,
    value = "",
  } = props;
  const { t } = useTranslation("common");

  const inputRef = useRef<InputRef>(null);
  const committedValueRef = useRef(value);
  const draftValueRef = useRef(value);
  const recordingRef = useRef(false);
  const shortcutsSuspendedRef = useRef(false);
  const suspendPromiseRef = useRef<Promise<boolean> | null>(null);
  const [draft, setDraft] = useState(value);
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    committedValueRef.current = value;

    if (recording) return;

    draftValueRef.current = value;
    setDraft(value);
  }, [recording, value]);

  useEffect(() => {
    return () => {
      if (!shortcutsSuspendedRef.current && !suspendPromiseRef.current) return;

      void resumeShortcutsAfterUnmount(
        suspendPromiseRef.current,
        shortcutsSuspendedRef.current,
      );
    };
  }, []);

  const displayValue = formatRecordedShortcut(draft);
  const showClearIcon = draft !== "" && !recording && !disabled;
  const inputPlaceholder = recording
    ? t("shortcutRecorder.press")
    : draft
      ? placeholder
      : t("shortcutRecorder.click");
  const fieldText = displayValue || inputPlaceholder;
  const content = draft ? (
    <Keycaps editable keys={getShortcutKeyDisplays(draft)} large />
  ) : (
    <span className="px-2">{inputPlaceholder}</span>
  );
  // The Input's own value is empty (the shortcut is drawn on top), so screen readers get it here.
  const valueId = useId();

  /**
   * Submits the recorded value; a ref makes sure finishing the keys and blur do not both save.
   */
  const commit = async (nextValue: string) => {
    if (nextValue === committedValueRef.current) return;

    committedValueRef.current = nextValue;
    await onChange?.(nextValue);
  };

  /**
   * Updates the draft ref and state together, so keyboard events and React renders stay in step.
   */
  const setDraftValue = (nextValue: string) => {
    draftValueRef.current = nextValue;
    setDraft(nextValue);
  };

  /**
   * Updates the recording ref and React state together, so the last keyup cannot clear a
   * submitted result.
   */
  const setRecordingState = (nextRecording: boolean) => {
    recordingRef.current = nextRecording;
    setRecording(nextRecording);
  };

  /**
   * On a clash, says who uses it and clears the draft, staying in recording mode for a new combo.
   */
  const resetConflictedDraft = (
    conflict: ShortcutRecorderConflict,
    nextValue: string,
  ) => {
    getMessageApi().warning(
      t("shortcutRecorder.conflict", {
        label: conflict.label,
        shortcut: formatRecordedShortcut(nextValue),
      }),
    );
    setDraftValue("");
  };

  /**
   * Unregisters the global shortcuts once and records the result; shared by fire-and-forget
   * entry points.
   */
  const runSuspendShortcuts = async () => {
    try {
      await suspendGlobalShortcuts();
      shortcutsSuspendedRef.current = true;
      suspendPromiseRef.current = null;

      return true;
    } catch (error) {
      log.error("suspend global shortcuts for recorder failed", error);
    }

    suspendPromiseRef.current = null;

    return false;
  };

  /**
   * Registers the global shortcuts again after recording, from Rust's current settings snapshot.
   */
  const resumeShortcuts = async () => {
    if (suspendPromiseRef.current) {
      await suspendPromiseRef.current;
    }
    if (!shortcutsSuspendedRef.current) return;

    shortcutsSuspendedRef.current = false;
    await resumeGlobalShortcuts();
  };

  /**
   * Starts unregistering when recording begins; focus is not blocked, but key handling waits for
   * it.
   */
  const suspendShortcuts = () => {
    if (shortcutsSuspendedRef.current) return;
    if (suspendPromiseRef.current) return;

    suspendPromiseRef.current = runSuspendShortcuts();
  };

  /**
   * Clears the current shortcut and leaves recording, so the placeholder shows "click to record"
   * again.
   */
  const clearShortcut = async () => {
    setDraftValue("");
    setRecordingState(false);
    await commit("");
    await resumeShortcuts();
    inputRef.current?.blur();
  };

  /**
   * On focus, start recording: clear the display and wait for a new combo.
   */
  const handleFocus = () => {
    if (disabled) return;
    if (recording) return;

    setDraftValue("");
    setRecordingState(true);
    suspendShortcuts();
  };

  /**
   * On blur, check the draft; an invalid one rolls back to the current outside value.
   */
  const handleBlur = async () => {
    if (!recordingRef.current) return;

    const draftValue = draftValueRef.current;
    const nextValue = isRecordableShortcut(draftValue) ? draftValue : value;
    const conflict = findShortcutConflict(nextValue, conflicts);
    if (conflict) {
      resetConflictedDraft(conflict, nextValue);
      setRecordingState(false);
      setDraftValue(value);
      await resumeShortcuts();

      return;
    }

    setDraftValue(nextValue);
    setRecordingState(false);
    await commit(nextValue);
    await resumeShortcuts();
  };

  /**
   * Catches the bubbling keyboard events and builds a shortcut literal Tauri can register.
   */
  const handleKeyDown = async (event: KeyboardEvent<HTMLFieldSetElement>) => {
    if (disabled) return;

    event.preventDefault();
    event.stopPropagation();

    if (suspendPromiseRef.current) {
      await suspendPromiseRef.current;
    }

    if (isClearKey(event)) {
      await clearShortcut();

      return;
    }

    if (event.key === "Escape") {
      await resumeShortcuts();
      inputRef.current?.blur();

      return;
    }

    const previewValue = buildShortcutPreviewFromEvent(event);
    if (!previewValue) return;

    setDraftValue(previewValue);

    const nextValue = buildShortcutFromEvent(event);
    if (!nextValue) return;
    if (!isRecordableShortcut(nextValue)) return;
    const conflict = findShortcutConflict(nextValue, conflicts);
    if (conflict) {
      resetConflictedDraft(conflict, nextValue);

      return;
    }

    setRecordingState(false);
    await commit(nextValue);
    await resumeShortcuts();
    inputRef.current?.blur();
  };

  /**
   * Stops keys pressed while recording from bubbling to page-level shortcut handlers.
   */
  const handleKeyUp = (event: KeyboardEvent<HTMLFieldSetElement>) => {
    if (disabled) return;

    event.preventDefault();
    event.stopPropagation();

    if (!recordingRef.current) return;

    const releasedKey = resolveShortcutEventKey(event);
    if (!releasedKey) return;

    const nextValue = removeShortcutKey(
      draftValueRef.current,
      releasedKey.shortcutKey,
    );

    setDraftValue(nextValue);
  };

  /**
   * Clears the shortcut when the clear icon is clicked.
   */
  const handleClearClick = async () => {
    await clearShortcut();
  };

  return (
    <fieldset
      className={cn(
        "group/shortcut-recorder relative w-fit border-0 p-0",
        className,
      )}
      disabled={disabled}
      onBlur={handleBlur}
      onKeyDown={handleKeyDown}
      onKeyUp={handleKeyUp}
    >
      <span className="sr-only" id={valueId}>
        {fieldText}
      </span>
      <span
        aria-hidden
        className="invisible flex h-10 min-w-10 items-center whitespace-pre px-1 text-sm"
      >
        {content}
      </span>
      <Input
        aria-describedby={valueId}
        aria-labelledby={labelId}
        className="absolute inset-0 w-full min-w-0 cursor-pointer"
        classNames={{
          input: "cursor-pointer text-transparent caret-transparent",
        }}
        disabled={disabled}
        onFocus={handleFocus}
        readOnly
        ref={inputRef}
        variant={recording ? "outlined" : "borderless"}
      />
      <AnimatePresence initial={false} mode="wait">
        <motion.span
          animate={{ opacity: 1, scale: 1 }}
          className={cn(
            "pointer-events-none absolute inset-0 flex items-center justify-center whitespace-pre rounded-1.5 px-1 text-sm",
            {
              "border border-ant-border border-dashed text-ant-secondary":
                !draft && !recording,
              "opacity-50": disabled,
              "text-ant-primary": recording,
            },
          )}
          exit={{ opacity: 0, scale: 0.98 }}
          initial={{ opacity: 0, scale: 0.98 }}
          key={fieldText}
          transition={motionTransition("press", "out")}
        >
          {content}
        </motion.span>
      </AnimatePresence>
      {showClearIcon && (
        <button
          aria-label={t("shortcutRecorder.clear")}
          className="pointer-events-none absolute top-1/2 right-full z-1 inline-flex size-6 -translate-y-1/2 cursor-pointer items-center justify-center border-0 bg-transparent p-0 text-ant-tertiary opacity-0 transition hover:text-ant-error group-hover/shortcut-recorder:pointer-events-auto group-hover/shortcut-recorder:opacity-100"
          data-shortcut-recorder-clear
          onClick={handleClearClick}
          onMouseDown={preventClearMouseDown}
          title={t("shortcutRecorder.clear")}
          type="button"
        >
          <i className="i-lucide:circle-x size-4" />
        </button>
      )}
    </fieldset>
  );
};

export default ShortcutRecorder;

/**
 * Only a lone delete key clears; with modifiers, combos such as Ctrl+Delete can still be recorded.
 */
function isClearKey(event: KeyboardEvent<HTMLFieldSetElement>) {
  if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) {
    return false;
  }

  return event.key === "Backspace" || event.key === "Delete";
}

/**
 * The clear button only clears; its mousedown must not start recording again.
 */
function preventClearMouseDown(event: MouseEvent<HTMLButtonElement>) {
  event.preventDefault();
  event.stopPropagation();
}

/**
 * On unmount, releases a pause request that may still be in flight, so the backend pause count
 * does not leak.
 */
async function resumeShortcutsAfterUnmount(
  suspendPromise: Promise<boolean> | null,
  suspended: boolean,
) {
  let shouldResume = suspended;
  if (suspendPromise) {
    shouldResume = await suspendPromise;
  }
  if (!shouldResume) return;

  await resumeGlobalShortcuts();
}

/**
 * Removes released keys from the draft; while recording only the keys still held are shown.
 */
function removeShortcutKey(value: string, shortcutKey: string) {
  return value
    .split("+")
    .filter((key) => {
      return key !== "" && key !== shortcutKey;
    })
    .join("+");
}
