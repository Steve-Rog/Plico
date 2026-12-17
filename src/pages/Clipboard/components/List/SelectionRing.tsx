import { type FC, useState } from "react";
import { cn } from "@/utils/cn";
import { cardLeft, RING_GAP } from "../../lib/cardLayout";

interface SelectionRingProps {
  index: number;
  isAnimated: boolean;
  /** Id of the card under the ring: when it stays and its index changes, the card moved. */
  itemId: string | null;
}

/**
 * The ring around the highlighted card (iOS-style). Its place follows from the card index, inside
 * the scroller, so it scrolls with the cards and slides from card to card with no measuring. When
 * its card moves with the list (a pin, a new copy) it slides at the cards' pace, so both arrive
 * together.
 */
const SelectionRing: FC<SelectionRingProps> = (props) => {
  const { index, isAnimated, itemId } = props;
  const [shown, setShown] = useState({ index, itemId });
  const [isCardMove, setIsCardMove] = useState(false);

  if (shown.index !== index || shown.itemId !== itemId) {
    setShown({ index, itemId });
    setIsCardMove(itemId !== null && shown.itemId === itemId);
  }

  return (
    <div
      className={cn("shelf-ring", {
        "duration-$motion-move": isAnimated && !isCardMove,
        "duration-$motion-shift": isAnimated && isCardMove,
        "transition-transform ease-$motion-ease-out motion-reduce:transition-none":
          isAnimated,
      })}
      style={{ transform: `translateX(${cardLeft(index) - RING_GAP}px)` }}
    />
  );
};

export default SelectionRing;
