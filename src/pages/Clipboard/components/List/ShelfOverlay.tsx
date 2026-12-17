import type { FC, Ref } from "react";
import SelectionRing from "./SelectionRing";

interface ShelfOverlayProps {
  activeIndex: number | null;
  /** Id of the card at `activeIndex`, when loaded. */
  activeItemId: string | null;
  isAnimated: boolean;
  /** Layer the copies of leaving cards are placed in (`useListMotion`). */
  leavingLayerRef: Ref<HTMLDivElement>;
}

/**
 * Decoration drawn over the cards inside the scroller: a zero-width, full-height layer that takes
 * no pointer events, so it scrolls with the cards and never changes the scroll width. It holds
 * the copies of leaving cards, then the selection ring above them.
 */
const ShelfOverlay: FC<ShelfOverlayProps> = (props) => {
  const { activeIndex, activeItemId, isAnimated, leavingLayerRef } = props;

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute top-0 left-0 h-full w-0"
    >
      <div className="absolute inset-0" ref={leavingLayerRef} />
      {activeIndex === null ? null : (
        <SelectionRing
          index={activeIndex}
          isAnimated={isAnimated}
          itemId={activeItemId}
        />
      )}
    </div>
  );
};

export default ShelfOverlay;
