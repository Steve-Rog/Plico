import { AnimatePresence, motion } from "motion/react";
import type { FC, ReactNode } from "react";
import { PREVIEW_CONTENT_TRANSITION } from "../constants";

interface PreviewContentTransitionProps {
  children: ReactNode;
  contentKey: string;
}

/**
 * A light fade / slide when the content changes, so swapping payloads is not a hard cut.
 */
const PreviewContentTransition: FC<PreviewContentTransitionProps> = (props) => {
  const { children, contentKey } = props;

  return (
    <AnimatePresence initial={false} mode="wait">
      <motion.div
        animate={{ opacity: 1, y: 0 }}
        className="flex min-h-0 flex-1 flex-col"
        exit={{ opacity: 0, y: -1 }}
        initial={{ opacity: 0, y: 1 }}
        key={contentKey}
        transition={PREVIEW_CONTENT_TRANSITION}
      >
        {children}
      </motion.div>
    </AnimatePresence>
  );
};

export default PreviewContentTransition;
