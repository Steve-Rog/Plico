import type { FC, ReactNode } from "react";
import { useTranslation } from "react-i18next";
import ScrollArea from "@/components/ScrollArea";
import { getClipboardShortcuts } from "@/constants/clipboardShortcuts";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import { getShortcutKeyDisplays } from "@/utils/shortcut";

/**
 * One key badge: a small gray rounded square, monospace for symbols or letters.
 */
const Kbd: FC<{ children: ReactNode }> = (props) => {
  const { children } = props;

  return (
    <span className="inline-flex h-6 min-w-6 items-center justify-center rounded-1.5 bg-ant-fill-secondary px-1.5 font-mono text-ant-secondary text-xs">
      {children}
    </span>
  );
};

/**
 * Shortcut cheat sheet of the vertical list: text and key badges only, no event bindings.
 */
const ShortcutList: FC = () => {
  const { t } = useTranslation("clipboard");
  const shelf = useShelfShortcuts();

  const shortcuts = getClipboardShortcuts("list", shelf);

  return (
    <ScrollArea
      className="-mx-3 max-h-120 w-72 px-3"
      contentClassName="flex flex-col gap-1"
    >
      {shortcuts.map((item) => {
        return (
          <div
            className="flex items-center justify-between gap-3 px-1 py-1"
            key={item.id}
          >
            <span className="text-sm">{t(`shortcuts.${item.id}`)}</span>

            <div className="flex items-center gap-1">
              {getShortcutKeyDisplays(item.keys).map((key, index) => {
                // biome-ignore lint/suspicious/noArrayIndexKey: a static sequence that never reorders
                return <Kbd key={index}>{key}</Kbd>;
              })}
            </div>
          </div>
        );
      })}
    </ScrollArea>
  );
};

export default ShortcutList;
