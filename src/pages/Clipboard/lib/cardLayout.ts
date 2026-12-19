import { cn } from "@/utils/cn";

/** Px from one card to the next (`w-75`). */
export const CARD_STEP = 300;
/** Px left of the first card (`pl-5`). */
export const CARD_INSET = 20;
/** Px width of a card: `w-75` minus `pr-4`. */
export const CARD_WIDTH = 284;
/** Px above the card, including the timeline label row (`pt-7`). */
export const CARD_TOP = 28;
/** Px below the card (`pb-3`). */
export const CARD_BOTTOM = 12;
/** Px from the card edge to the outer edge of the selection ring. */
export const RING_GAP = 5;

/**
 * Left edge of the card at `index` inside the list scroller, in px: positions follow from the
 * index, so the ring and moving cards need no DOM measuring.
 */
export const cardLeft = (index: number) => {
  return CARD_INSET + index * CARD_STEP;
};

/**
 * The first slot includes the shelf's leading inset. Every slot reserves the same space above
 * the card for a timeline label, so the virtual list's measurements stay stable.
 */
export const getSlotClass = (index: number) => {
  return cn("relative h-full shrink-0 pt-7 pr-4 pb-3", {
    "w-75": index !== 0,
    "w-80 pl-5": index === 0,
  });
};
