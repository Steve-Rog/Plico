import { useEventListener, useMount, useUnmount } from "ahooks";
import { Alert, App, Button } from "antd";
import type { FC } from "react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  closeTextEditor,
  getClipboardItemText,
  getTextEditorSession,
  type TextEditorSession,
  updateClipboardItemText,
} from "@/commands";
import Tooltip from "@/components/Tooltip";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { log } from "@/utils/log";

interface TextStats {
  lines: number;
  characters: number;
  /** Only whitespace: saving is refused. */
  blank: boolean;
}

type ConfirmHandle = ReturnType<
  ReturnType<typeof App.useApp>["modal"]["confirm"]
>;

const EMPTY_STATS: TextStats = { blank: true, characters: 0, lines: 0 };

/** Delay before the line / character count follows the typing (a 1 MB text costs a few ms). */
const STATS_DELAY_MS = 150;

const SAVE_KEY_LABEL = isMac ? "⌘S" : "Ctrl+S";

/**
 * Counts lines and characters of the editor text.
 */
const measureText = (text: string): TextStats => {
  let lines = 1;
  let index = text.indexOf("\n");

  while (index !== -1) {
    lines += 1;
    index = text.indexOf("\n", index + 1);
  }

  return { blank: !/\S/.test(text), characters: text.length, lines };
};

/**
 * Text editor window above the shelf. Rust opens it for one item (`text-editor://session`);
 * the page loads the full text, saves it with `update_clipboard_item_text` and asks Rust to close
 * the window. The text area is uncontrolled: a long text is not copied through React state on
 * every keystroke.
 */
const TextEditor: FC = () => {
  const { t } = useTranslation(["clipboard", "common"]);
  const { modal } = App.useApp();

  const [session, setSession] = useState<TextEditorSession | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [stats, setStats] = useState<TextStats>(EMPTY_STATS);
  const [monospace, setMonospace] = useState(false);
  const [saving, setSaving] = useState(false);
  /** The text differs from the item's: Save is enabled only then. */
  const [changed, setChanged] = useState(false);

  const textAreaRef = useRef<HTMLTextAreaElement>(null);
  const sessionIdRef = useRef(0);
  const originalTextRef = useRef("");
  const statsTimerRef = useRef<number>(void 0);
  const confirmRef = useRef<ConfirmHandle | null>(null);
  /** A session event arrived: the first-render pull may be older, so it is dropped. */
  const sessionEventSeenRef = useRef(false);

  const canSave = loaded && changed && !stats.blank && !saving;

  useMount(async () => {
    const current = await getTextEditorSession();
    if (!current || sessionEventSeenRef.current) return;

    await startSession(current);
  });

  useUnmount(() => {
    window.clearTimeout(statsTimerRef.current);
  });

  useTauriListen<TextEditorSession | null>(
    TAURI_EVENT.TEXT_EDITOR_SESSION,
    (event) => {
      const next = event.payload;

      sessionEventSeenRef.current = true;

      if (!next) {
        resetEditor();

        return;
      }

      if (next.sessionId === sessionIdRef.current) return;

      void startSession(next);
    },
  );

  useEventListener("keydown", (event: KeyboardEvent) => {
    // 229: WebKit sends the key that ends an IME composition after `compositionend`.
    if (
      !session ||
      confirmRef.current ||
      event.isComposing ||
      event.keyCode === 229
    ) {
      return;
    }

    const modifier = isMac ? event.metaKey : event.ctrlKey;
    const key = event.key.toLowerCase();

    if (modifier && (key === "s" || key === "enter")) {
      event.preventDefault();
      void save();

      return;
    }

    if (event.key === "Escape") {
      event.preventDefault();
      cancel();
    }
  });

  /**
   * Shows a new item: loads its full text into the text area and focuses it at the start.
   */
  const startSession = async (next: TextEditorSession) => {
    sessionIdRef.current = next.sessionId;
    dismissConfirm();
    setSession(next);
    setLoaded(false);
    setSaving(false);
    setChanged(false);
    window.clearTimeout(statsTimerRef.current);
    setStats(EMPTY_STATS);
    writeText("");

    try {
      const text = await getClipboardItemText(next.itemId);
      if (sessionIdRef.current !== next.sessionId) return;

      originalTextRef.current = text;
      writeText(text);
      setStats(measureText(text));
      setLoaded(true);
      focusStart();
    } catch {
      // `call` already showed why; there is nothing to edit.
      if (sessionIdRef.current !== next.sessionId) return;

      await close();
    }
  };

  /**
   * Empties the page when Rust closed the editor (the shelf hid), freeing the text.
   */
  const resetEditor = () => {
    sessionIdRef.current = 0;
    dismissConfirm();
    window.clearTimeout(statsTimerRef.current);
    originalTextRef.current = "";
    writeText("");
    setSession(null);
    setLoaded(false);
    setSaving(false);
    setChanged(false);
    setStats(EMPTY_STATS);
  };

  const dismissConfirm = () => {
    confirmRef.current?.destroy();
    confirmRef.current = null;
  };

  const writeText = (text: string) => {
    const textArea = textAreaRef.current;
    if (!textArea) return;

    textArea.value = text;
  };

  const readText = () => {
    return textAreaRef.current?.value ?? "";
  };

  const focusStart = () => {
    requestAnimationFrame(() => {
      const textArea = textAreaRef.current;
      if (!textArea) return;

      textArea.focus();
      textArea.setSelectionRange(0, 0);
      textArea.scrollTop = 0;
    });
  };

  const isDirty = () => {
    return loaded && readText() !== originalTextRef.current;
  };

  const handleInput = () => {
    // Enabled at once; the debounced check below turns it off again if the edit was undone.
    setChanged(true);
    window.clearTimeout(statsTimerRef.current);
    statsTimerRef.current = window.setTimeout(() => {
      const text = readText();

      setStats(measureText(text));
      setChanged(text !== originalTextRef.current);
    }, STATS_DELAY_MS);
  };

  const close = async () => {
    try {
      await closeTextEditor();
    } catch {
      // `call` already showed why.
    }
  };

  /**
   * Saves the text and closes the editor; unchanged text closes without writing. On a failed
   * save the editor stays open with the text (the error was already shown).
   */
  const save = async () => {
    if (!session || !loaded || saving) return;

    const text = readText();
    if (!/\S/.test(text)) return;

    if (text === originalTextRef.current) {
      await close();

      return;
    }

    const sessionId = sessionIdRef.current;

    setSaving(true);

    try {
      await updateClipboardItemText(session.itemId, text);
      if (sessionIdRef.current !== sessionId) return;

      await close();
    } catch (error) {
      log.warn("save edited text failed", error);
    } finally {
      setSaving(false);
    }
  };

  /**
   * Closes the editor; with unsaved changes asks first.
   */
  const cancel = () => {
    if (saving) return;

    if (!isDirty()) {
      void close();

      return;
    }

    const handle = modal.confirm({
      afterClose: () => {
        // A confirm destroyed for a new session closes after the next one may have opened.
        if (confirmRef.current !== handle) return;

        confirmRef.current = null;
        textAreaRef.current?.focus();
      },
      // Enter keeps the text: the destructive choice needs a deliberate click.
      autoFocusButton: "cancel",
      cancelText: t("clipboard:textEdit.keepEditing"),
      // The window is transparent around the rounded panel: the mask must not fill the corners.
      classNames: { mask: "rounded-3.5" },
      content: t("clipboard:textEdit.discardContent"),
      okButtonProps: { danger: true },
      okText: t("clipboard:textEdit.discard"),
      onOk: close,
      title: t("clipboard:textEdit.discardTitle"),
    });

    confirmRef.current = handle;
  };

  const toggleMonospace = () => {
    setMonospace((value) => {
      return !value;
    });
    textAreaRef.current?.focus();
  };

  return (
    <div className="flex h-screen flex-col overflow-hidden rounded-3.5 border border-ant-border bg-ant-container text-editor-page">
      <header
        className="flex shrink-0 items-center gap-2 border-ant-border-secondary border-b py-2 pr-2 pl-4"
        data-tauri-drag-region
      >
        <span
          className="flex-1 truncate font-medium text-base"
          data-tauri-drag-region
        >
          {t("clipboard:textEdit.title")}
        </span>

        <Tooltip title={t("clipboard:textEdit.monospace")}>
          <Button
            aria-label={t("clipboard:textEdit.monospace")}
            aria-pressed={monospace}
            className={cn({ "text-ant-primary!": monospace })}
            icon={<i aria-hidden="true" className="i-lucide:code size-4" />}
            onClick={toggleMonospace}
            type="text"
          />
        </Tooltip>

        <Tooltip title={t("clipboard:textEdit.close")}>
          <Button
            aria-label={t("clipboard:textEdit.close")}
            icon={<i aria-hidden="true" className="i-lucide:x size-4" />}
            onClick={cancel}
            type="text"
          />
        </Tooltip>
      </header>

      {session?.richText && (
        <Alert
          banner
          className="shrink-0"
          showIcon
          title={t("clipboard:textEdit.richTextWarning")}
          type="warning"
        />
      )}

      <textarea
        aria-label={t("clipboard:textEdit.title")}
        autoCapitalize="off"
        autoComplete="off"
        autoCorrect="off"
        className={cn(
          "min-h-0 flex-1 select-text resize-none bg-transparent py-3 text-ant-text text-base leading-relaxed",
          { "font-mono text-sm": monospace },
        )}
        onInput={handleInput}
        placeholder={t("clipboard:textEdit.placeholder")}
        readOnly={!loaded}
        ref={textAreaRef}
        spellCheck={false}
      />

      <footer className="flex shrink-0 items-center gap-3 border-ant-border-secondary border-t py-2 pr-2 pl-4">
        <span className="flex-1 truncate text-ant-secondary text-xs">
          {loaded &&
            `${t("clipboard:textEdit.lines", { count: stats.lines })} · ${t(
              "clipboard:textEdit.characters",
              { count: stats.characters },
            )}`}
        </span>

        <span className="hidden text-ant-secondary text-xs sm:inline">
          {t("clipboard:textEdit.saveHint", { key: SAVE_KEY_LABEL })}
        </span>

        <Button disabled={saving} onClick={cancel}>
          {t("common:actions.cancel")}
        </Button>

        <Button
          disabled={!canSave}
          loading={saving}
          onClick={save}
          type="primary"
        >
          {t("common:actions.save")}
        </Button>
      </footer>
    </div>
  );
};

export default TextEditor;
