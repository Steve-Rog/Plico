import type { FC } from "react";
import { getSlotClass } from "../../lib/cardLayout";

interface ListPlaceholderProps {
  index: number;
}

/**
 * Stand-in for an item whose page is still loading, the size of the real card.
 */
const ListPlaceholder: FC<ListPlaceholderProps> = (props) => {
  const { index } = props;

  return (
    <div aria-hidden="true" className={getSlotClass(index)}>
      <div className="shelf-skeleton size-full rounded-4 bg-ant-fill-quaternary" />
    </div>
  );
};

export default ListPlaceholder;
