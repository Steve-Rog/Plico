// Every tab-bar button is `relative`, so it sits above the sliding pill drawn once under the tabs
// (`SlidingPill`), and shrinks a little while pressed.

/** Round icon button of the tab bar (range, type, more / new), as high as a pinboard tab. */
export const GROUP_BUTTON_CLASS =
  "relative flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent p-0 transition-[color,background-color,scale] duration-$motion-press ease-$motion-ease-out active:scale-96 motion-reduce:transition-none motion-reduce:active:scale-100";

/** Paste-style pinboard tab in the shelf: color dot + name. */
export const SHELF_TAB_CLASS =
  "relative flex h-8 shrink-0 cursor-pointer items-center gap-2 rounded-full border-0 bg-transparent px-3.5 text-sm transition-[color,background-color,scale] duration-$motion-press ease-$motion-ease-out active:scale-96 motion-reduce:transition-none motion-reduce:active:scale-100";

/**
 * Selected / idle text of every tab-bar button; the selected look is the sliding pill under it.
 */
export const getSelectedClasses = (selected: boolean) => {
  return {
    "text-ant-secondary hover:bg-ant-fill-tertiary": !selected,
    "text-ant-text": selected,
  };
};
