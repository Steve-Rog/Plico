import type { FC } from "react";
import { cn } from "@/utils/cn";
import SecretDust from "./SecretDust";

/** Longer secrets use smaller text, so more of them fits the card. */
const LARGE_SECRET_CHARS = 72;

interface ShelfSecretBodyProps {
  isDrifting: boolean;
  /** The clear text, only while the card is held; null keeps it covered. */
  text: string | null;
}

/**
 * A covered secret: dust, and the text in the page only while the user holds it to read it.
 */
const ShelfSecretBody: FC<ShelfSecretBodyProps> = (props) => {
  const { isDrifting, text } = props;

  return (
    <div className="relative size-full overflow-hidden">
      {text !== null && (
        <div
          className={cn(
            "shelf-fade-in size-full overflow-hidden whitespace-pre-wrap break-all p-3 font-mono",
            {
              "text-lg leading-7": text.length <= LARGE_SECRET_CHARS,
              "text-xs leading-4.5": text.length > LARGE_SECRET_CHARS,
            },
          )}
        >
          {text}
        </div>
      )}
      <SecretDust isDrifting={isDrifting} isScattered={text !== null} />
    </div>
  );
};

export default ShelfSecretBody;
