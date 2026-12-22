/** Mini cards the deck draws; the others are only counted. */
const MAX_DECK_CARDS = 5;
/** Degrees between two cards of the fan. */
const FAN_STEP_DEG = 9;
/** Px between two cards of the fan. */
const FAN_STEP_PX = 26;

/** Px width of the deck with its margin: a highlighted card this near to its side is covered. */
export const DECK_REACH = 270;

export interface DeckCard {
  id: string;
  /** Place in the paste order, from 1. */
  order: number;
}

/**
 * The cards the deck draws, in paste order: all of them, or the first ones and the last added.
 */
export function deckCards(ids: readonly string[]): DeckCard[] {
  const cards = ids.map((id, index) => {
    return { id, order: index + 1 };
  });
  if (cards.length <= MAX_DECK_CARDS) return cards;

  return [...cards.slice(0, MAX_DECK_CARDS - 1), ...cards.slice(-1)];
}

/**
 * Where the card at `index` of `count` stands in the fan, around its middle.
 */
export function fanTransform(index: number, count: number) {
  const place = index - (count - 1) / 2;

  return `translate(${place * FAN_STEP_PX}px, ${Math.abs(place) * 4}px) rotate(${place * FAN_STEP_DEG}deg)`;
}

/**
 * The side of the shelf the deck stands on: it moves away only when the highlighted card would be
 * under it.
 */
export function deckSide(
  current: "left" | "right",
  card: { left: number; right: number },
  shelfWidth: number,
): "left" | "right" {
  if (current === "right" && card.right > shelfWidth - DECK_REACH)
    return "left";
  if (current === "left" && card.left < DECK_REACH) return "right";

  return current;
}
