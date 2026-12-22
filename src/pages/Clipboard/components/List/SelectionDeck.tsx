import {
  type CSSProperties,
  type FC,
  type RefObject,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useTranslation } from "react-i18next";
import AssetImage from "@/components/AssetImage";
import type { ClipboardItem } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { animationTiming, prefersReducedMotion } from "@/utils/motion";
import { cardLine } from "../../lib/cardLine";
import { getCardShape } from "../../lib/cardShape";
import { cardTint } from "../../lib/cardTint";
import { deckCards, deckSide, fanTransform } from "../../lib/deck";

interface SelectionDeckProps {
  /** The highlighted card: the deck never stands over it. */
  activeItemId: string | null;
  findItemById: (id: string) => ClipboardItem | null;
  /** The multi-selection, in paste order. */
  ids: string[];
  itemElementMapRef: RefObject<Map<string, HTMLDivElement>>;
  /** Sensitive cards show only a lock. */
  redactSecrets: boolean;
}

/**
 * The cards of the multi-selection gathered in a fan, in the order Enter pastes them: each one
 * flies in from its card. Decoration only: it takes no pointer events and the count is in the top
 * bar.
 */
const SelectionDeck: FC<SelectionDeckProps> = (props) => {
  const { activeItemId, findItemById, ids, itemElementMapRef, redactSecrets } =
    props;
  const [side, setSide] = useState<"left" | "right">("right");
  /** Cards seen while selected: the list drops the ones scrolled far away. */
  const [seen] = useState(() => {
    return new Map<string, ClipboardItem>();
  });
  const cards = deckCards(ids);

  useLayoutEffect(() => {
    const active = activeItemId && itemElementMapRef.current.get(activeItemId);
    if (!active) return;

    const rect = active.getBoundingClientRect();
    setSide((current) => {
      return deckSide(current, rect, window.innerWidth);
    });
  }, [activeItemId, itemElementMapRef]);

  return (
    <div
      aria-hidden="true"
      className={cn("pointer-events-none absolute bottom-8 z-10 h-32 w-60", {
        "left-3": side === "left",
        "right-3": side === "right",
      })}
    >
      {cards.map((card, index) => {
        const item = findItemById(card.id) ?? seen.get(card.id) ?? null;
        if (item) seen.set(card.id, item);

        return (
          <DeckMiniCard
            from={itemElementMapRef.current.get(card.id)}
            isLocked={Boolean(item?.isSensitive && redactSecrets)}
            item={item}
            key={card.id}
            order={card.order}
            transform={fanTransform(index, cards.length)}
          />
        );
      })}
    </div>
  );
};

interface DeckMiniCardProps {
  /** The card it stands for, when on screen: where it flies in from. */
  from: HTMLElement | undefined;
  isLocked: boolean;
  item: ClipboardItem | null;
  order: number;
  transform: string;
}

/**
 * One card of the deck: its place in the paste order and the first words, or its picture.
 */
const DeckMiniCard: FC<DeckMiniCardProps> = (props) => {
  const { from, isLocked, item, order, transform } = props;
  const { i18n, t } = useTranslation("clipboard");
  const rootRef = useRef<HTMLDivElement>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: flies in once, from where its card is then
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root || !from || prefersReducedMotion()) return;

    const start = from.getBoundingClientRect();
    const end = root.getBoundingClientRect();
    const x = start.left + start.width / 2 - (end.left + end.width / 2);
    const y = start.top + start.height / 2 - (end.top + end.height / 2);
    root.animate(
      [
        {
          opacity: 0,
          transform: `translate(${x}px, ${y}px) scale(${start.width / root.offsetWidth})`,
        },
        { opacity: 1, transform },
      ],
      { ...animationTiming("move", "out"), duration: 320 },
    );
  }, []);

  const shape = item && getCardShape(item, i18n.language);
  const line =
    item && shape && !isLocked
      ? cardLine(item, shape, t, i18n.language, isMac, new Date())
      : null;
  const image = isLocked ? void 0 : item?.imageThumbnailPath;
  const style = {
    "--card-tint": item ? cardTint(item) : "var(--ant-color-border)",
    transform,
  } as CSSProperties;

  return (
    <div
      className="shelf-deck-card absolute top-0 left-18 flex h-28 w-24 origin-bottom flex-col overflow-hidden rounded-3 p-2 transition-transform duration-$motion-move ease-$motion-ease-out motion-reduce:transition-none"
      ref={rootRef}
      style={style}
    >
      <span className="flex h-5 min-w-5 shrink-0 items-center justify-center self-start rounded-full bg-ant-primary px-1 font-semibold text-ant-bg-base text-xs tabular-nums">
        {order}
      </span>
      {isLocked && (
        <i
          aria-hidden="true"
          className="i-lucide:lock m-auto size-6 text-ant-secondary"
        />
      )}
      {image && (
        <AssetImage
          className="mt-1.5 min-h-0 w-full flex-1 rounded-1.5 object-cover"
          src={image}
        />
      )}
      {line && !image && (
        <span
          className={cn("mt-1.5 line-clamp-4 break-words text-xs leading-4", {
            "font-mono": line.mono,
          })}
        >
          {line.text}
        </span>
      )}
    </div>
  );
};

export default SelectionDeck;
