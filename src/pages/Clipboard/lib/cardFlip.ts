import type { PasteFormat, PasteFormatChoice } from "@/types/clipboard";

/** A card turned to show what "Paste as" would paste. */
export interface CardFlip {
  formats: PasteFormatChoice[];
  index: number;
  itemId: string;
  /** Goes up with every turn, so the same format shown twice still turns the card. */
  turn: number;
  /** The text is a secret the shelf masks: the card shows dust instead. */
  isMasked: boolean;
  /** Which way the card turns: 1 to the next format, -1 to the previous one. */
  direction: -1 | 1;
  /** The converted text; null until it arrives. */
  text: string | null;
  /** Why the format could not be shown. */
  problem: string | null;
}

type FlipKeyFields = Pick<
  KeyboardEvent,
  "altKey" | "ctrlKey" | "key" | "metaKey" | "repeat" | "shiftKey"
>;

export type FlipKeyAction =
  | { id: "step"; direction: -1 | 1 }
  | { id: "paste" }
  | { id: "close" }
  /** The key belongs to the turned card but does nothing (auto-repeat). */
  | { id: "ignore" }
  /** The card turns back and the list handles the key as usual. */
  | { id: "leave" };

/** Forms whose spacing carries meaning: shown in monospace, like code cards. */
const MONO_FORMATS = new Set<PasteFormat>([
  "codeBlock",
  "coloredCode",
  "inlineCode",
  "jsonCompact",
  "jsonPretty",
  "markdown",
  "markdownLink",
  "sqlFormatted",
  "withoutPrompts",
  "xmlIndented",
]);

const MODIFIER_KEYS = new Set(["Alt", "Control", "Meta", "Shift"]);

export function isMonoFormat(format: PasteFormat) {
  return MONO_FORMATS.has(format);
}

/**
 * What a key does while a card is turned; null for a modifier on its own, which changes nothing.
 */
export function resolveFlipKey(event: FlipKeyFields): FlipKeyAction | null {
  const { altKey, ctrlKey, key, metaKey, repeat, shiftKey } = event;
  if (MODIFIER_KEYS.has(key)) return null;
  if (key === "Escape") return { id: "close" };

  const hasOtherModifier = ctrlKey || metaKey || shiftKey;
  if (hasOtherModifier) return { id: "leave" };

  if (key === "Enter") {
    // ⌥ / Alt+Enter turned the card; held down, or held a moment longer than ⌥, it must not paste.
    if (repeat) return { id: "ignore" };

    return altKey ? { id: "close" } : { id: "paste" };
  }

  // With ⌥ / Alt still down from the turn too.
  if (key === "ArrowLeft" || key === "ArrowRight") {
    if (repeat) return { id: "ignore" };

    return { direction: key === "ArrowLeft" ? -1 : 1, id: "step" };
  }

  return { id: "leave" };
}

/**
 * The next format's index, around at both ends.
 */
export function stepFormat(index: number, direction: -1 | 1, count: number) {
  return (index + direction + count) % count;
}
