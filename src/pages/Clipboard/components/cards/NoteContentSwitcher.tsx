import { motion, useReducedMotion } from "motion/react";
import type { FC, ReactNode } from "react";
import { useLayoutEffect, useRef, useState } from "react";
import { cn } from "@/utils/cn";
import NoteAnnotation from "./NoteAnnotation";

interface NoteContentSwitcherProps {
  /**
   * The note; shown by default, switched to the original clipboard content on hover.
   */
  note: string;
  /**
   * The original clipboard content, rendered by the kind's card and passed in.
   */
  children: ReactNode;
  /**
   * Whether the original content shows; driven by the whole card's hover state.
   */
  showOriginal: boolean;
}

/**
 * Content switcher of items with a note: the note by default, the original content while the
 * pointer is over the content area;
 * both stay in the DOM and only the visible layer is measured, so the virtual list never reads
 * the height
 * of an unmounted, empty layer at the moment of the hover switch.
 */
const NoteContentSwitcher: FC<NoteContentSwitcherProps> = (props) => {
  const { children, note, showOriginal } = props;
  const shouldReduceMotion = useReducedMotion();
  const noteRef = useRef<HTMLDivElement>(null);
  const originalRef = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState<number | "auto">("auto");
  const transition = {
    duration: shouldReduceMotion ? 0 : 0.18,
    ease: "easeOut",
  } as const;

  useLayoutEffect(() => {
    const node = showOriginal ? originalRef.current : noteRef.current;

    if (!node) return;

    const updateHeight = () => {
      const nextHeight = node.getBoundingClientRect().height;

      setHeight((current) => {
        return current === nextHeight ? current : nextHeight;
      });
    };

    updateHeight();

    if (typeof ResizeObserver === "undefined") return;

    const observer = new ResizeObserver(updateHeight);
    observer.observe(node);

    return () => {
      observer.disconnect();
    };
  }, [showOriginal]);

  return (
    <motion.div
      animate={{ height }}
      className="relative overflow-hidden"
      initial={false}
      transition={transition}
    >
      <motion.div
        animate={{ opacity: showOriginal ? 0 : 1 }}
        aria-hidden={showOriginal}
        className={cn("absolute inset-x-0 top-0", {
          "pointer-events-none invisible": showOriginal,
        })}
        initial={false}
        ref={noteRef}
        transition={transition}
      >
        <NoteAnnotation note={note} />
      </motion.div>

      <motion.div
        animate={{ opacity: showOriginal ? 1 : 0 }}
        aria-hidden={!showOriginal}
        className={cn("absolute inset-x-0 top-0", {
          "pointer-events-none invisible": !showOriginal,
        })}
        initial={false}
        ref={originalRef}
        transition={transition}
      >
        {children}
      </motion.div>
    </motion.div>
  );
};

export default NoteContentSwitcher;
