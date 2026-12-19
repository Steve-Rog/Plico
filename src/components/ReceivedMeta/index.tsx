import type { FC } from "react";
import { cn } from "@/utils/cn";

interface ReceivedMetaProps {
  /** Where the card comes from, e.g. "From PC-Studio"; none for a local card. */
  from?: string;
  /** Size, dimensions or length. */
  meta: string;
  /** Localized copy date and time. */
  copiedAt?: string;
}

/**
 * Preview metadata keeps the copy time visible when the panel gets narrow.
 */
const ReceivedMeta: FC<ReceivedMetaProps> = (props) => {
  const { from, meta, copiedAt } = props;

  if (!from && !copiedAt) return <div className="truncate">{meta}</div>;

  return (
    <div className="flex min-w-0" title={from}>
      {from && <span className="truncate">{from}</span>}
      <span
        className={cn(
          { "min-w-0 truncate": Boolean(copiedAt), "shrink-0": !copiedAt },
          "whitespace-pre",
        )}
      >
        {from ? ` · ${meta}` : meta}
      </span>
      {copiedAt && (
        <span className="shrink-0 whitespace-pre">{` · ${copiedAt}`}</span>
      )}
    </div>
  );
};

export default ReceivedMeta;
