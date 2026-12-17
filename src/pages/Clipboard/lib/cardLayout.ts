import { cn } from "@/utils/cn";

/** Px from one card to the next (`w-75`). */
export const CARD_STEP = 300;
/** Px left of the first card (`pl-5`). */
export const CARD_INSET = 20;
/** Px width of a card: `w-75` minus `pr-4`. */
export const CARD_WIDTH = 284;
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
 * Classes of the slot around the card at `index`. Square cards: the width matches the height the
 * 340 px shelf leaves for a card (`SHELF_HEIGHT_LOGICAL` in Rust); the first slot is wider by its
 * leading inset, so every card has the same size and the virtual list's measurements stay stable.
 */
export const getSlotClass = (index: number) => {
  return cn("h-full shrink-0 py-3 pr-4", {
    "w-75": index !== 0,
    "w-80 pl-5": index === 0,
  });
};
