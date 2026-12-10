import type { KeyboardEvent as ReactKeyboardEvent } from "react";
import { isMac } from "@/utils/is";

export type ShortcutPattern = string | readonly string[];

interface ShortcutKey {
  eventKey: string;
  shortcutKey: string;
}

const MODIFIER_EVENT_KEYS = ["Shift", "Control", "Alt", "Meta"] as const;

const MODIFIER_SHORTCUT_KEY: Record<string, string> = {
  Alt: "Alt",
  Control: "Control",
  Meta: "Command",
  Shift: "Shift",
};

const NAMED_SHORTCUT_KEY: Record<string, string> = {
  ArrowDown: "ArrowDown",
  ArrowLeft: "ArrowLeft",
  ArrowRight: "ArrowRight",
  ArrowUp: "ArrowUp",
  Backquote: "`",
  Backslash: "\\",
  Backspace: "Backspace",
  BracketLeft: "[",
  BracketRight: "]",
  Comma: ",",
  Delete: "Delete",
  End: "End",
  Enter: "Enter",
  Equal: "=",
  Escape: "Esc",
  Home: "Home",
  Insert: "Insert",
  Minus: "-",
  PageDown: "PageDown",
  PageUp: "PageUp",
  Period: ".",
  Quote: "'",
  Semicolon: ";",
  Slash: "/",
  Space: "Space",
  Tab: "Tab",
};

const KEY_DISPLAY: Record<string, string> = {
  Alt: isMac ? "⌥" : "Alt",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  Backquote: "`",
  Backslash: "\\",
  Backspace: isMac ? "⌫" : "Backspace",
  Cmd: isMac ? "⌘" : "Ctrl",
  CmdOrCtrl: isMac ? "⌘" : "Ctrl",
  Comma: ",",
  Command: isMac ? "⌘" : "Win",
  CommandOrControl: isMac ? "⌘" : "Ctrl",
  Control: isMac ? "⌃" : "Ctrl",
  Ctrl: isMac ? "⌃" : "Ctrl",
  Delete: isMac ? "⌦" : "Del",
  Down: "↓",
  End: isMac ? "↘" : "End",
  Enter: isMac ? "⏎" : "Enter",
  Equal: "=",
  Esc: isMac ? "⎋" : "Esc",
  Escape: isMac ? "⎋" : "Esc",
  Home: isMac ? "↖" : "Home",
  Left: "←",
  Meta: isMac ? "⌘" : "Win",
  Minus: "-",
  Mod: isMac ? "⌘" : "Ctrl",
  Option: isMac ? "⌥" : "Alt",
  PageDown: isMac ? "⇟" : "PgDn",
  PageUp: isMac ? "⇞" : "PgUp",
  Period: ".",
  Quote: "'",
  Return: isMac ? "⏎" : "Enter",
  Right: "→",
  Semicolon: ";",
  Shift: isMac ? "⇧" : "Shift",
  Slash: "/",
  Space: isMac ? "␣" : "Space",
  Super: isMac ? "⌘" : "Win",
  Tab: isMac ? "⇥" : "Tab",
  Up: "↑",
};

/**
 * Turns one shortcut key into the label or symbol the current platform shows.
 */
export const getShortcutKeyDisplay = (key: string) => {
  const normalizedKey = key.trim();
  const display = KEY_DISPLAY[normalizedKey];

  if (display) return display;

  if (/^Key[A-Z]$/.test(normalizedKey)) {
    return normalizedKey.slice(3);
  }

  if (/^Digit[0-9]$/.test(normalizedKey)) {
    return normalizedKey.slice(5);
  }

  if (normalizedKey.length === 1) {
    return normalizedKey.toUpperCase();
  }

  return normalizedKey;
};

/**
 * Splits a shortcut combo into the current platform's key labels, one kbd badge each.
 */
export const getShortcutKeyDisplays = (shortcut: ShortcutPattern) => {
  const keys: readonly string[] =
    typeof shortcut === "string" ? shortcut.split("+") : shortcut;

  return keys.map((key) => {
    return getShortcutKeyDisplay(key);
  });
};

/**
 * Formats a shortcut combo as one line for the current platform.
 */
export const formatShortcutDisplay = (
  shortcut: ShortcutPattern,
  separator = " + ",
) => {
  return getShortcutKeyDisplays(shortcut).join(separator);
};

/**
 * Normalizes a shortcut literal so conflict checks ignore case and extra spaces.
 */
export const normalizeShortcutValue = (value: string) => {
  return value
    .split("+")
    .map((key) => {
      return key.trim().toLowerCase();
    })
    .filter((key) => {
      return key !== "";
    })
    .join("+");
};

export interface ShortcutRecorderConflict {
  label: string;
  value: string;
}

/** Looks up a recorded combo in the conflicts supplied by its caller. */
export const findShortcutConflict = (
  nextValue: string,
  conflicts: readonly ShortcutRecorderConflict[],
) => {
  const normalizedNextValue = normalizeShortcutValue(nextValue);
  if (!normalizedNextValue) return null;

  return (
    conflicts.find((conflict) => {
      return normalizeShortcutValue(conflict.value) === normalizedNextValue;
    }) ?? null
  );
};

/**
 * Whether a keyboard event comes from a modifier pressed alone.
 */
export const isShortcutModifierEventKey = (eventKey: string) => {
  return MODIFIER_EVENT_KEYS.some((modifierKey) => {
    return modifierKey === eventKey;
  });
};

/**
 * Maps a KeyboardEvent to a key part Tauri global shortcut can parse.
 */
export const resolveShortcutEventKey = (
  event: KeyboardEvent | ReactKeyboardEvent,
) => {
  const { code, key } = event;

  if (isShortcutModifierEventKey(key)) {
    return {
      eventKey: key,
      shortcutKey: MODIFIER_SHORTCUT_KEY[key],
    };
  }

  if (/^Key[A-Z]$/.test(code)) {
    return {
      eventKey: code,
      shortcutKey: code.slice(3),
    };
  }

  if (/^Digit[0-9]$/.test(code)) {
    return {
      eventKey: code,
      shortcutKey: code.slice(5),
    };
  }

  if (isShortcutFunctionKey(key)) {
    return {
      eventKey: key,
      shortcutKey: key,
    };
  }

  const namedKey = NAMED_SHORTCUT_KEY[code] ?? NAMED_SHORTCUT_KEY[key];
  if (!namedKey) return null;

  return {
    eventKey: code,
    shortcutKey: namedKey,
  };
};

/**
 * The full shortcut combo of the current keyboard event, modifiers in the platform's usual order.
 */
export const buildShortcutFromEvent = (
  event: KeyboardEvent | ReactKeyboardEvent,
) => {
  const primaryKey = resolveShortcutEventKey(event);

  if (!primaryKey) return null;

  if (isShortcutModifierEventKey(primaryKey.eventKey)) {
    return null;
  }

  const modifiers = resolvePressedShortcutModifiers(event, primaryKey);
  const shortcutKeys = [...modifiers, primaryKey.shortcutKey];

  if (isShortcutFunctionKey(primaryKey.shortcutKey)) {
    return shortcutKeys.join("+");
  }

  if (modifiers.length === 0) return null;

  return shortcutKeys.join("+");
};

/**
 * The shortcut combo for the recording preview; modifiers alone are allowed, so it shows as soon
 * as they are pressed.
 */
export const buildShortcutPreviewFromEvent = (
  event: KeyboardEvent | ReactKeyboardEvent,
) => {
  const primaryKey = resolveShortcutEventKey(event);

  if (!primaryKey) return null;

  const modifiers = resolvePressedShortcutModifiers(event, primaryKey);

  if (isShortcutModifierEventKey(primaryKey.eventKey)) {
    return [...modifiers, primaryKey.shortcutKey].join("+");
  }

  return [...modifiers, primaryKey.shortcutKey].join("+");
};

/**
 * Formats the shortcut being recorded as the current platform shows it.
 */
export const formatRecordedShortcut = (value: string) => {
  if (!value) return "";

  return getShortcutKeyDisplays(value).join(isMac ? "" : "+");
};

/**
 * Whether the recorded combo meets the minimum for a usable global shortcut.
 */
export const isRecordableShortcut = (value: string) => {
  if (!value) return false;

  const parts = value.split("+");
  const primaryKey = parts[parts.length - 1];

  if (!primaryKey) return false;

  if (isShortcutFunctionKey(primaryKey)) {
    return true;
  }

  return parts.length > 1;
};

/**
 * The modifier list from the key state, never repeating the main key as a modifier.
 */
const resolvePressedShortcutModifiers = (
  event: KeyboardEvent | ReactKeyboardEvent,
  primaryKey: ShortcutKey,
) => {
  const modifiers: string[] = [];

  pushShortcutModifier(modifiers, event.metaKey, "Command", primaryKey);
  pushShortcutModifier(modifiers, event.ctrlKey, "Control", primaryKey);
  pushShortcutModifier(modifiers, event.altKey, "Alt", primaryKey);
  pushShortcutModifier(modifiers, event.shiftKey, "Shift", primaryKey);

  return modifiers;
};

/**
 * Adds a modifier only when it really is part of the combo; a modifier alone is no shortcut.
 */
const pushShortcutModifier = (
  modifiers: string[],
  pressed: boolean,
  shortcutKey: string,
  primaryKey: ShortcutKey,
) => {
  if (!pressed) return;
  if (primaryKey.shortcutKey === shortcutKey) return;

  modifiers.push(shortcutKey);
};

/**
 * Whether the main key is a function key that can be recorded on its own.
 */
const isShortcutFunctionKey = (key: string) => {
  return /^F([1-9]|1[0-2])$/.test(key);
};
