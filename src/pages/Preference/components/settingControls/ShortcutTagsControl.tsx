import type { FC } from "react";
import Keycaps from "@/components/Keycaps";
import { getShortcutKeyDisplays } from "@/utils/shortcut";
import type { PreferenceSetting } from "../../types/preferences";

interface ShortcutTagsControlProps {
  setting: PreferenceSetting;
}

/**
 * Shows a read-only shortcut as keys for the current platform: the fixed keys of the
 * clipboard window (the editable ⌘ / Ctrl actions use `ShelfShortcutKeyControl`).
 */
const ShortcutTagsControl: FC<ShortcutTagsControlProps> = (props) => {
  const { setting } = props;

  if (setting.control.type !== "shortcutTags") return null;

  return (
    <Keycaps alternatives keys={getShortcutKeyDisplays(setting.control.keys)} />
  );
};

export default ShortcutTagsControl;
