import { AnimatePresence, motion } from "motion/react";
import type { FC, ReactNode } from "react";
import { PREVIEW_CONTENT_TRANSITION } from "../constants";

interface PreviewContentTransitionProps {
  children: ReactNode;
  contentKey: string;
}

/**
 * One cross-fade when the content changes, so swapping payloads is not a hard cut: the old and
 * the new layer overlap (`mode="sync"`), both filling the panel, which has explicit sizes.
 */
const PreviewContentTransition: FC<PreviewContentTransitionProps> = (props) => {
  const { children, contentKey } = props;

  return (
    <AnimatePresence initial={false} mode="sync">
      <motion.div
        animate={{ opacity: 1 }}
        className="absolute inset-0 flex flex-col"
        exit={{ opacity: 0 }}
        initial={{ opacity: 0 }}
        key={contentKey}
        transition={PREVIEW_CONTENT_TRANSITION}
      >
        {children}
      </motion.div>
    </AnimatePresence>
  );
};

export default PreviewContentTransition;
