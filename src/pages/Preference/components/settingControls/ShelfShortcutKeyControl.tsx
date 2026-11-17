import { Button } from "antd";
import {
  type FC,
  type KeyboardEvent,
  type MouseEvent,
  useId,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import Tooltip from "@/components/Tooltip";
import {
  DEFAULT_SHELF_SHORTCUTS,
  findShelfLetterConflict,
} from "@/constants/clipboardShortcuts";
import type { Settings } from "@/types/settings";
import { cn } from "@/utils/cn";
import { getMessageApi } from "@/utils/feedback";
import { formatShortcutDisplay, getShortcutKeyDisplay } from "@/utils/shortcut";
import type { PreferenceSetting } from "../../types/preferences";
import type { ControlProps } from "./types";

interface ShelfShortcutKeyControlProps extends ControlProps {
  setting: PreferenceSetting;
  settings: Settings;
  value: string;
}

/**
 * The key of one editable ⌘ / Ctrl action of the clipboard window: the modifier is fixed, the user
 * clicks the field (or tabs to it and presses Enter) and presses a letter; Backspace clears it. A reserved letter or one another action has is refused
 * with a message naming it; ✕ leaves the action without a key, ↺ gives back the default.
 */
const ShelfShortcutKeyControl: FC<ShelfShortcutKeyControlProps> = (props) => {
  const { t } = useTranslation(["preferences", "clipboard"]);
  const { disabled, labelId, onChange, setting, settings, value } = props;
  const [recording, setRecording] = useState(false);
  const fieldRef = useRef<HTMLButtonElement>(null);
  const valueId = useId();

  if (setting.control.type !== "shelfShortcutKey") return null;

  const id = setting.control.shortcutId;
  const defaultLetter = DEFAULT_SHELF_SHORTCUTS[id];
  const modifier = getShortcutKeyDisplay("CmdOrCtrl");
  const fieldText = recording
    ? t("shelfShortcutKey.press")
    : value
      ? `${modifier} ${value}`
      : t("shelfShortcutKey.none");

  /**
   * Ends recording and leaves the field, so the next key goes back to the page.
   */
  const finishRecording = () => {
    setRecording(false);
    fieldRef.current?.blur();
  };

  /**
   * Saves a letter, or explains why it cannot be this action's key (recording goes on).
   */
  const chooseLetter = async (letter: string) => {
    const conflict = findShelfLetterConflict(
      settings.shortcuts.shelf,
      id,
      letter,
    );
    const shortcut = formatShortcutDisplay(`CmdOrCtrl+${letter}`);

    if (conflict?.kind === "reserved") {
      getMessageApi().warning(t("shelfShortcutKey.reserved", { shortcut }));
      return;
    }

    if (conflict?.kind === "taken") {
      getMessageApi().warning(
        t("shelfShortcutKey.taken", {
          label: t(`clipboard:shortcuts.${conflict.id}`),
          shortcut,
        }),
      );
      return;
    }

    finishRecording();
    await onChange(setting, letter);
  };

  /**
   * While recording: a letter records it (the layout's letter, as the shelf matches it; the
   * physical key only when the layout gives no Latin letter), Backspace / Delete clear the key,
   * Escape stops. Not recording: Enter or Space start. Tab always moves on.
   */
  const handleKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === "Tab") return;

    event.preventDefault();
    event.stopPropagation();

    if (event.key === "Escape") {
      finishRecording();
      return;
    }

    if (!recording) {
      if (event.key === "Enter" || event.key === " ") setRecording(true);
      return;
    }

    if (event.key === "Backspace" || event.key === "Delete") {
      finishRecording();
      void onChange(setting, "");
      return;
    }

    const typed = event.key.toUpperCase();
    const letter = /^[A-Z]$/.test(typed)
      ? typed
      : event.code.startsWith("Key")
        ? event.code.slice(3)
        : "";
    if (!letter) return;

    void chooseLetter(letter);
  };

  /**
   * A click starts recording; WebKit does not focus a clicked button, so focus it here.
   */
  const handleFieldClick = (event: MouseEvent<HTMLButtonElement>) => {
    event.currentTarget.focus();
    setRecording(true);
  };

  const stopRecording = () => {
    setRecording(false);
  };

  const clearKey = async () => {
    await onChange(setting, "");
  };

  /**
   * Gives back the default letter, unless another action took it meanwhile.
   */
  const resetKey = async () => {
    await chooseLetter(defaultLetter);
  };

  return (
    <div className="flex items-center gap-1">
      <Tooltip title={recording ? void 0 : t("shelfShortcutKey.hint")}>
        <button
          aria-describedby={valueId}
          aria-labelledby={labelId}
          className={cn(
            "flex h-8 min-w-32 items-center justify-center rounded-1.5 border border-ant-border border-solid bg-ant-container px-2 font-mono text-sm outline-none transition-colors focus-visible:border-ant-primary",
            {
              "border-ant-primary": recording,
              "cursor-not-allowed opacity-50": disabled,
              "text-ant-secondary": recording || !value,
            },
          )}
          disabled={disabled}
          onBlur={stopRecording}
          onClick={handleFieldClick}
          onKeyDown={handleKeyDown}
          ref={fieldRef}
          type="button"
        >
          <span id={valueId}>{fieldText}</span>
        </button>
      </Tooltip>

      <Tooltip title={t("shelfShortcutKey.clear")}>
        <Button
          aria-label={t("shelfShortcutKey.clear")}
          disabled={disabled || !value}
          icon={<i className="i-lucide:x text-sm" />}
          onClick={clearKey}
          size="small"
          type="text"
        />
      </Tooltip>

      <Tooltip title={t("shelfShortcutKey.reset")}>
        <Button
          aria-label={t("shelfShortcutKey.reset")}
          disabled={disabled || value === defaultLetter}
          icon={<i className="i-lucide:rotate-ccw text-sm" />}
          onClick={resetKey}
          size="small"
          type="text"
        />
      </Tooltip>
    </div>
  );
};

export default ShelfShortcutKeyControl;
