import type { FC } from "react";
import { getShortcutKeyDisplays } from "@/utils/shortcut";
import type { PreferenceSetting } from "../../types/preferences";

interface ShortcutTagsControlProps {
  setting: PreferenceSetting;
}

/**
 * Shows a read-only shortcut as key badges for the current platform: the fixed keys of the
 * clipboard window (the editable ⌘ / Ctrl actions use `ShelfShortcutKeyControl`).
 */
const ShortcutTagsControl: FC<ShortcutTagsControlProps> = (props) => {
  const { setting } = props;

  if (setting.control.type !== "shortcutTags") return null;

  return (
    <div className="flex items-center gap-1">
      {getShortcutKeyDisplays(setting.control.keys).map((key, index) => {
        return (
          <kbd
            className="inline-flex h-6 min-w-6 items-center justify-center rounded-1.5 bg-ant-fill-secondary px-1.5 font-mono text-ant-secondary text-xs"
            // biome-ignore lint/suspicious/noArrayIndexKey: a static sequence that never reorders
            key={index}
          >
            {key}
          </kbd>
        );
      })}
    </div>
  );
};

export default ShortcutTagsControl;
