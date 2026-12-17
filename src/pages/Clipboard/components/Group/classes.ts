/** Square icon button of the tab bar (range, type, more / new). */
export const GROUP_BUTTON_CLASS =
  "flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-2 border-0 bg-transparent p-0 transition-[color,background-color,box-shadow,transform] duration-$motion-press ease-$motion-ease-out motion-reduce:transition-none";

/** Paste-style pinboard tab in the shelf: color dot + name. */
export const SHELF_TAB_CLASS =
  "flex h-8 shrink-0 cursor-pointer items-center gap-2 rounded-full border-0 bg-transparent px-3.5 text-sm transition-[color,background-color,box-shadow,transform] duration-$motion-press ease-$motion-ease-out motion-reduce:transition-none";

/**
 * Selected / idle look shared by every tab-bar button.
 */
export const getSelectedClasses = (selected: boolean) => {
  return {
    "shelf-pill-active text-ant-text": selected,
    "text-ant-secondary hover:bg-ant-fill-tertiary": !selected,
  };
};
