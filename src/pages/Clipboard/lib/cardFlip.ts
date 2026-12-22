import type { PasteFormat, PasteFormatChoice } from "@/types/clipboard";
import { isSpaceKey } from "./shelfKeymap";

/** The side with the QR code of a link, pasted as an image: not one of Rust's `PasteFormat`s. */
export const QR_SIDE = "qr";

/** A side a card can turn to: a "paste as" form, or the QR code of a link. */
export interface FlipSide extends Omit<PasteFormatChoice, "format"> {
  format: PasteFormat | typeof QR_SIDE;
}

/**
 * What a turned card does with its text: an ordinary one just shows it; a secret the shelf masks is
 * `covered` by dust until the user uncovers it, then `shown` in every format until it turns back.
 */
export type FlipSecret = "none" | "covered" | "shown";

/** Bytes a QR code of the card's size can carry and still be read by a phone. */
const MAX_QR_BYTES = 600;

/** A card turned to show what "Paste as" would paste. */
export interface CardFlip {
  formats: FlipSide[];
  index: number;
  itemId: string;
  /** Goes up with every turn, so the same format shown twice still turns the card. */
  turn: number;
  secret: FlipSecret;
  /** Which way the card turns: 1 to the next format, -1 to the previous one. */
  direction: -1 | 1;
  /** The converted text, or the SVG of the QR code; null until it arrives. */
  text: string | null;
  /** Why the format could not be shown. */
  problem: string | null;
}

type FlipKeyFields = Pick<
  KeyboardEvent,
  "altKey" | "code" | "ctrlKey" | "key" | "metaKey" | "repeat" | "shiftKey"
>;

export type FlipKeyAction =
  | { id: "step"; direction: -1 | 1 }
  | { id: "paste" }
  | { id: "close" }
  /** Uncovers the secret, in the format shown. */
  | { id: "reveal" }
  /** The key belongs to the turned card but does nothing (auto-repeat). */
  | { id: "ignore" }
  /** The card turns back and the list handles the key as usual. */
  | { id: "leave" };

/** Forms whose spacing carries meaning: shown in monospace, like code cards. */
const MONO_FORMATS = new Set<FlipSide["format"]>([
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

export function isMonoFormat(format: FlipSide["format"]) {
  return MONO_FORMATS.has(format);
}

/**
 * Whether the QR code of `text` can still be read from the card.
 */
export function fitsQrCode(text: string) {
  return new TextEncoder().encode(text).length <= MAX_QR_BYTES;
}

/**
 * What a key does while a card is turned; null for a modifier on its own, which changes nothing.
 */
export function resolveFlipKey(
  event: FlipKeyFields,
  secret: FlipSecret,
): FlipKeyAction | null {
  const { altKey, ctrlKey, key, metaKey, repeat, shiftKey } = event;
  if (MODIFIER_KEYS.has(key)) return null;
  if (key === "Escape") return { id: "close" };

  // Space may still be down from reading the card before it turned.
  if (isSpaceKey(event) && secret !== "none")
    return { id: secret === "covered" && !repeat ? "reveal" : "ignore" };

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
