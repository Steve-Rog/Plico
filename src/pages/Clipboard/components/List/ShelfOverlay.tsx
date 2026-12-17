import type { FC } from "react";
import SelectionRing from "./SelectionRing";

interface ShelfOverlayProps {
  activeIndex: number | null;
  isAnimated: boolean;
}

/**
 * Decoration drawn over the cards inside the scroller: a zero-width, full-height layer that takes
 * no pointer events, so it scrolls with the cards and never changes the scroll width.
 */
const ShelfOverlay: FC<ShelfOverlayProps> = (props) => {
  const { activeIndex, isAnimated } = props;

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute top-0 left-0 h-full w-0"
    >
      {activeIndex === null ? null : (
        <SelectionRing index={activeIndex} isAnimated={isAnimated} />
      )}
    </div>
  );
};

export default ShelfOverlay;
