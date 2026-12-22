import type { FC } from "react";
import { useTranslation } from "react-i18next";
import { cn } from "@/utils/cn";
import { type CardFlip, isMonoFormat, QR_SIDE } from "../../lib/cardFlip";
import { getCardTextTier } from "../../lib/cardShape";
import LinkQrCode from "./LinkQrCode";
import SecretDust from "./SecretDust";

interface ShelfFlipBodyProps {
  flip: CardFlip;
}

/**
 * The turned side of a card: the text "Paste as" would paste, always as plain text (dust for a
 * covered secret), then the format's name and its place among the card's formats.
 */
const ShelfFlipBody: FC<ShelfFlipBodyProps> = (props) => {
  const { flip } = props;
  const { t } = useTranslation("clipboard");
  const { formats, index, problem, secret, text } = flip;
  const choice = formats[index];
  if (!choice) return null;

  const isQr = choice.format === QR_SIDE;
  const isMono = isMonoFormat(choice.format);
  const tier = getCardTextTier(text ?? "");

  return (
    <div className="flex size-full flex-col">
      <div
        className={cn("relative min-h-0 flex-1 overflow-hidden", {
          "p-1": isQr && !problem,
          "p-3": !isQr || problem,
        })}
      >
        {isQr && text !== null && (
          <div className="shelf-fade-in size-full">
            <LinkQrCode value={text} />
          </div>
        )}
        {secret !== "none" && (
          <SecretDust isDrifting={false} isScattered={secret === "shown"} />
        )}
        {problem && (
          <span className="text-ant-secondary text-sm">{problem}</span>
        )}
        {!problem && !isQr && text !== null && (
          <div
            className={cn("shelf-fade-in whitespace-pre-wrap break-words", {
              "font-medium text-2xl leading-8":
                !isMono && (tier === "headline" || tier === "large"),
              "font-mono text-xs leading-4.5": isMono,
              "text-lg leading-7": !isMono && tier === "medium",
              "text-sm leading-5": !isMono && tier === "long",
            })}
          >
            {text}
          </div>
        )}
      </div>
      <div
        aria-live="polite"
        className="flex h-7 shrink-0 items-center gap-1.5 px-3 text-xs"
      >
        <i
          aria-hidden="true"
          className={cn("size-3 shrink-0", {
            "i-lucide:clipboard-paste": !isQr,
            "i-lucide:qr-code": isQr,
          })}
        />
        <span className="truncate font-semibold">{choice.label}</span>
        {formats.length > 1 && (
          <span className="ml-auto flex shrink-0 items-center gap-0.5 text-ant-secondary tabular-nums">
            <i aria-hidden="true" className="i-lucide:chevron-left size-3" />
            {t("card.formatPosition", {
              index: index + 1,
              total: formats.length,
            })}
            <i aria-hidden="true" className="i-lucide:chevron-right size-3" />
          </span>
        )}
      </div>
    </div>
  );
};

export default ShelfFlipBody;
