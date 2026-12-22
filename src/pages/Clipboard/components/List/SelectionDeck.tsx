import { AnimatePresence, motion } from "motion/react";
import {
  type CSSProperties,
  type FC,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { ClipboardItem } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import {
  cssEasing,
  motionTransition,
  prefersReducedMotion,
} from "@/utils/motion";
import { cardTint } from "../../lib/cardTint";
import { deckCards, deckSide, fanTransform } from "../../lib/deck";
import MiniCardBody from "../cards/MiniCardBody";

/** Time a card takes to fly to the deck, and between one card and the next, ms. */
const FLY_MS = 380;
const FLY_STAGGER_MS = 40;
/** Top of the flight's arc, px above the straight line. */
const FLY_ARC = 28;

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
  const [isFirstDraw, setIsFirstDraw] = useState(true);

  useEffect(() => {
    setIsFirstDraw(false);
  }, []);

  useLayoutEffect(() => {
    const active = activeItemId && itemElementMapRef.current.get(activeItemId);
    if (!active) return;

    const rect = active.getBoundingClientRect();
    setSide((current) => {
      return deckSide(current, rect, window.innerWidth);
    });
  }, [activeItemId, itemElementMapRef]);

  return (
    <motion.div
      aria-hidden="true"
      className={cn(
        "shelf-deck pointer-events-none absolute bottom-8 left-3 z-10 h-32 w-60",
        { "shelf-deck-right": side === "right" },
      )}
      // The selection was pasted or dropped: the cards sink out of sight.
      exit={{ opacity: 0, y: prefersReducedMotion() ? 0 : 24 }}
      transition={motionTransition("enter", "out")}
    >
      <AnimatePresence initial={false}>
        {cards.map((card, index) => {
          const item = findItemById(card.id) ?? seen.get(card.id) ?? null;
          if (item) seen.set(card.id, item);

          return (
            <motion.div
              className="absolute inset-0"
              exit={{ opacity: 0, y: prefersReducedMotion() ? 0 : 16 }}
              key={card.id}
              transition={motionTransition("exit", "out")}
            >
              <DeckMiniCard
                delay={deckDelay(index, isFirstDraw)}
                from={itemElementMapRef.current.get(card.id)}
                isLocked={Boolean(item?.isSensitive && redactSecrets)}
                item={item}
                order={card.order}
                transform={fanTransform(index, cards.length)}
              />
            </motion.div>
          );
        })}
      </AnimatePresence>
    </motion.div>
  );
};

/**
 * The first cards leave one after another, in paste order; a card added later leaves at once.
 */
function deckDelay(index: number, isFirstDraw: boolean) {
  return isFirstDraw ? index * FLY_STAGGER_MS : 0;
}

interface DeckMiniCardProps {
  /** Ms to wait before flying in. */
  delay: number;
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
  const { delay, from, isLocked, item, order, transform } = props;
  const rootRef = useRef<HTMLDivElement>(null);

  // biome-ignore lint/correctness/useExhaustiveDependencies: flies in once, from where its card is then
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root || !from || prefersReducedMotion()) return;

    const { offsetHeight, offsetWidth } = root;
    const start = from.getBoundingClientRect();
    const place = root.parentElement?.getBoundingClientRect();
    if (!place) return;

    // From the card's middle, measured where the mini card stands before it takes its fan place;
    // it grows from its bottom edge, so the middle moves up with the scale.
    const scale = start.width / offsetWidth;
    const x =
      start.left +
      start.width / 2 -
      (place.left + root.offsetLeft + offsetWidth / 2);
    const y =
      start.top +
      start.height / 2 -
      (place.top + root.offsetTop + offsetHeight - (scale * offsetHeight) / 2);
    root.animate(
      [
        {
          opacity: 0,
          transform: `translate(${x}px, ${y}px) scale(${scale})`,
        },
        {
          offset: 0.45,
          opacity: 1,
          transform: `translate(${x * 0.35}px, ${y * 0.35 - FLY_ARC}px) scale(${1 + (scale - 1) * 0.3})`,
        },
        { opacity: 1, transform },
      ],
      {
        delay,
        duration: FLY_MS,
        easing: cssEasing("out"),
        fill: "backwards",
      },
    );
  }, []);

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
      {item && (
        <div className="mt-1.5 flex min-h-0 w-full flex-1 flex-col">
          <MiniCardBody isLocked={isLocked} item={item} lines={4} />
        </div>
      )}
    </div>
  );
};

export default SelectionDeck;
