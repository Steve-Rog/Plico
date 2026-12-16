import type { FC } from "react";

interface ReceivedMetaProps {
  /** Where the card comes from, e.g. "From PC-Studio"; none for a local card. */
  from?: string;
  /** Size, dimensions or length. */
  meta: string;
}

/**
 * Metadata line of a card: a long device name is cut, what follows it never is.
 */
const ReceivedMeta: FC<ReceivedMetaProps> = (props) => {
  const { from, meta } = props;

  if (!from) return <div className="truncate">{meta}</div>;

  return (
    <div className="flex min-w-0" title={from}>
      <span className="truncate">{from}</span>
      <span className="shrink-0 whitespace-pre">{` · ${meta}`}</span>
    </div>
  );
};

export default ReceivedMeta;
