import type { FC } from "react";
import Highlight from "@/components/Highlight";
import { cn } from "@/utils/cn";
import type { Ticket } from "../../lib/ticket";

interface ShelfTicketBodyProps {
  keyword: string;
  /** The copied text, shown as it is while searching so a match is never split. */
  summary: string;
  ticket: Ticket;
}

/**
 * A ticket: the project in its own color (the card's tint), the number large, then the title or
 * the branch it was copied with.
 */
const ShelfTicketBody: FC<ShelfTicketBodyProps> = (props) => {
  const { keyword, summary, ticket } = props;
  const { detail, isBranch, number, project } = ticket;

  if (keyword) {
    return (
      <div className="line-clamp-5 whitespace-pre-wrap break-words p-3 font-medium text-2xl leading-8">
        <Highlight keyword={keyword} text={summary.trim()} />
      </div>
    );
  }

  return (
    <div className="flex size-full min-w-0 flex-col items-start gap-2 whitespace-normal p-3">
      <span
        className="rounded-2 px-2.5 py-0.5 font-semibold text-ant-light-solid text-base"
        style={{ background: "var(--card-tint)" }}
      >
        {project}
      </span>
      <span className="font-semibold text-5xl tabular-nums leading-none tracking-tight">
        {number}
      </span>
      {detail && (
        <span
          className={cn("mt-1 max-w-full text-ant-secondary", {
            "line-clamp-2 break-all font-mono text-xs": isBranch,
            "line-clamp-2 break-words text-sm": !isBranch,
          })}
          title={detail}
        >
          {detail}
        </span>
      )}
    </div>
  );
};

export default ShelfTicketBody;
