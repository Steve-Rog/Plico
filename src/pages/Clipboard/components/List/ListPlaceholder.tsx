import type { FC } from "react";
import { cn } from "@/utils/cn";

interface ListPlaceholderProps {
  index: number;
}

/**
 * Stand-in for an item whose page is still loading, the size of the real card.
 */
const ListPlaceholder: FC<ListPlaceholderProps> = (props) => {
  const { index } = props;

  return (
    <div
      aria-hidden="true"
      className={cn("h-full shrink-0 py-3 pr-4", {
        "w-75": index !== 0,
        "w-80 pl-5": index === 0,
      })}
    >
      <div className="shelf-skeleton size-full rounded-4 bg-ant-fill-quaternary" />
    </div>
  );
};

export default ListPlaceholder;
