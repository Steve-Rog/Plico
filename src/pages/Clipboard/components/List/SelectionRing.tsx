import type { FC } from "react";
import { cn } from "@/utils/cn";
import { cardLeft, RING_GAP } from "../../lib/cardLayout";

interface SelectionRingProps {
  index: number;
  isAnimated: boolean;
}

/**
 * The ring around the highlighted card (iOS-style). Its place follows from the card index, inside
 * the scroller, so it scrolls with the cards and slides from card to card with no measuring.
 */
const SelectionRing: FC<SelectionRingProps> = (props) => {
  const { index, isAnimated } = props;

  return (
    <div
      className={cn("shelf-ring", {
        "transition-transform duration-$motion-move ease-$motion-ease-out motion-reduce:transition-none":
          isAnimated,
      })}
      style={{ transform: `translateX(${cardLeft(index) - RING_GAP}px)` }}
    />
  );
};

export default SelectionRing;
