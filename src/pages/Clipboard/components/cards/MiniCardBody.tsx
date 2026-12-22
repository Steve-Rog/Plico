import type { FC } from "react";
import { useTranslation } from "react-i18next";
import AssetImage from "@/components/AssetImage";
import type { ClipboardItem } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { cardLine } from "../../lib/cardLine";
import { getCardShape } from "../../lib/cardShape";

interface MiniCardBodyProps {
  /** A masked sensitive card: only a lock. */
  isLocked: boolean;
  item: ClipboardItem;
  /** Lines of text that fit the card. */
  lines: 3 | 4;
}

/**
 * What a very small card shows: its picture, or its first words.
 */
const MiniCardBody: FC<MiniCardBodyProps> = (props) => {
  const { isLocked, item, lines } = props;
  const { i18n, t } = useTranslation("clipboard");

  if (isLocked) {
    return (
      <i
        aria-hidden="true"
        className="i-lucide:lock m-auto size-5 text-ant-secondary"
      />
    );
  }

  if (item.imageThumbnailPath) {
    return (
      <AssetImage
        className="min-h-0 w-full flex-1 rounded-1.5 object-cover"
        src={item.imageThumbnailPath}
      />
    );
  }

  const shape = getCardShape(item, i18n.language);
  const line = cardLine(item, shape, t, i18n.language, isMac, new Date());

  return (
    <span
      className={cn("min-w-0 break-words text-xs leading-4", {
        "font-mono": line.mono,
        "line-clamp-3": lines === 3,
        "line-clamp-4": lines === 4,
      })}
    >
      {line.text}
    </span>
  );
};

export default MiniCardBody;
