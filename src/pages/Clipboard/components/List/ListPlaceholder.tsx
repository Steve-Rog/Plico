import type { FC } from "react";
import { cn } from "@/utils/cn";

interface ListPlaceholderProps {
  index: number;
  isShelf: boolean;
}

/**
 * Stand-in for an item whose page is still loading, the size of the real card.
 */
const ListPlaceholder: FC<ListPlaceholderProps> = (props) => {
  const { index, isShelf } = props;

  if (isShelf) {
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
  }

  return (
    <div aria-hidden="true" className={cn("px-3", { "pt-3": index !== 0 })}>
      <div className="shelf-skeleton min-h-24 rounded-2 border border-ant-border-secondary bg-ant-fill-quaternary p-2">
        <div className="flex items-center gap-1 text-ant-secondary text-xs">
          <span className="size-4 rounded-1 bg-ant-fill-secondary" />
          <span className="h-3 w-16 rounded-1 bg-ant-fill-secondary" />
        </div>
        <div className="mt-3 flex flex-col gap-2">
          <span className="h-3 w-9/12 rounded-1 bg-ant-fill-secondary" />
          <span className="h-3 w-6/12 rounded-1 bg-ant-fill-secondary" />
        </div>
      </div>
    </div>
  );
};

export default ListPlaceholder;
