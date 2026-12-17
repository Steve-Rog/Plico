import type { DOMAttributes, FC, MouseEvent } from "react";
import ClipboardGroupIcon from "@/components/ClipboardGroupIcon";
import KeyHint from "@/components/KeyHint";
import Tooltip from "@/components/Tooltip";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import type {
  ClipboardGroupIcon as ClipboardGroupIconValue,
  ClipboardRange,
  ClipboardTypeFilter,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { GROUP_BUTTON_CLASS, getSelectedClasses } from "./classes";

interface FilterButtonProps {
  /** Drop feedback classes when the button is a drop target (Preferiti). */
  dropClassName?: string;
  /** Windows browser drag handlers when the button is a drop target (Preferiti). */
  dropHandlers?: Pick<
    DOMAttributes<HTMLElement>,
    "onDragEnter" | "onDragLeave" | "onDragOver" | "onDrop"
  >;
  icon: ClipboardGroupIconValue;
  label: string;
  onClick: (event: MouseEvent<HTMLButtonElement>) => void;
  selected: boolean;
  /** Shows the ⌘Q hint on the range the shortcut switches to. */
  showShortcutHint?: boolean;
  type: "category" | "range";
  value: ClipboardRange | ClipboardTypeFilter;
}

/**
 * A range (all / favorites) or type icon button of the tab bar; the click reads `data-type` and
 * `data-value`.
 */
const FilterButton: FC<FilterButtonProps> = (props) => {
  const {
    dropClassName,
    dropHandlers,
    icon,
    label,
    onClick,
    selected,
    showShortcutHint,
    type,
    value,
  } = props;
  const rangeLetter = useShelfShortcuts().toggleRange;

  return (
    <Tooltip title={label}>
      <button
        className={cn(
          GROUP_BUTTON_CLASS,
          dropClassName,
          getSelectedClasses(selected),
        )}
        data-pill={`${type === "range" ? "range" : "type"}:${value}`}
        data-type={type}
        data-value={value}
        {...dropHandlers}
        onClick={onClick}
        type="button"
      >
        {showShortcutHint ? (
          <KeyHint hintKey={rangeLetter}>
            <ClipboardGroupIcon icon={icon} selected={selected} />
          </KeyHint>
        ) : (
          <ClipboardGroupIcon icon={icon} selected={selected} />
        )}
      </button>
    </Tooltip>
  );
};

export default FilterButton;
