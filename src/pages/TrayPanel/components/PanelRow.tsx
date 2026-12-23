import type { FC } from "react";
import { cn } from "@/utils/cn";
import { formatRecordedShortcut } from "@/utils/shortcut";

interface PanelRowProps {
  /** UnoCSS icon class. */
  icon: string;
  label: string;
  /** The global shortcut that does the same, as settings store it. */
  shortcut?: string;
  onClick: () => void;
}

/** A menu line of the tray panel, with its global shortcut on the right. */
const PanelRow: FC<PanelRowProps> = (props) => {
  const { icon, label, shortcut, onClick } = props;

  return (
    <button
      className="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-2 border-0 bg-transparent px-2.5 text-left text-ant-text text-sm transition-colors hover:bg-ant-fill-secondary motion-reduce:transition-none"
      onClick={onClick}
      type="button"
    >
      <i
        aria-hidden="true"
        className={cn(icon, "size-4 shrink-0 text-ant-secondary")}
      />
      <span className="min-w-0 flex-1 truncate">{label}</span>
      {shortcut ? (
        <kbd className="shrink-0 font-sans text-ant-tertiary text-xs">
          {formatRecordedShortcut(shortcut)}
        </kbd>
      ) : null}
    </button>
  );
};

export default PanelRow;
