import type { CSSProperties, DOMAttributes, FC, MouseEvent } from "react";
import ClipboardGroupIcon from "@/components/ClipboardGroupIcon";
import Dropdown, { type DropdownMenuItems } from "@/components/Dropdown";
import type { ClipboardGroupRecord } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import {
  GROUP_BUTTON_CLASS,
  getSelectedClasses,
  SHELF_TAB_CLASS,
} from "./classes";

interface PinboardTabProps {
  dropClassName: string;
  /** Windows browser drag handlers (empty on macOS). */
  dropHandlers: Pick<
    DOMAttributes<HTMLElement>,
    "onDragEnter" | "onDragLeave" | "onDragOver" | "onDrop"
  >;
  isShelf: boolean;
  menuItems: DropdownMenuItems;
  onClick: (event: MouseEvent<HTMLButtonElement>) => void;
  onContextMenu: (event: MouseEvent<HTMLButtonElement>) => void;
  onMenuClick: (info: { key: string }) => void;
  record: ClipboardGroupRecord;
  selected: boolean;
}

/**
 * One custom pinboard in the tab bar: a color dot and the name in the shelf, its icon in the
 * vertical list. Right click opens the pinboard menu; the click reads `data-group-id`.
 */
const PinboardTab: FC<PinboardTabProps> = (props) => {
  const {
    dropClassName,
    dropHandlers,
    isShelf,
    menuItems,
    onClick,
    onContextMenu,
    onMenuClick,
    record,
    selected,
  } = props;

  return (
    <Dropdown
      menu={{
        items: menuItems,
        onClick: onMenuClick,
      }}
      tooltip={record.name}
      trigger={["contextMenu"]}
    >
      <button
        className={cn(
          isShelf ? SHELF_TAB_CLASS : GROUP_BUTTON_CLASS,
          dropClassName,
          getSelectedClasses(selected),
        )}
        data-group-id={record.id}
        {...dropHandlers}
        onClick={onClick}
        onContextMenu={onContextMenu}
        style={getDropColorStyle(record.color)}
        type="button"
      >
        {isShelf ? (
          <>
            <span
              className="size-3 shrink-0 rounded-full bg-ant-fill"
              style={record.color ? { background: record.color } : void 0}
            />
            <span className="max-w-32 truncate">{record.name}</span>
          </>
        ) : (
          <ClipboardGroupIcon icon={record.icon} selected={selected} />
        )}
      </button>
    </Dropdown>
  );
};

/**
 * Drop-state color of a pinboard tab: its own color, so the tab fills with it while a card hovers.
 */
function getDropColorStyle(color: string | null | undefined) {
  if (!color) return void 0;

  return { "--drop-color": color } as CSSProperties;
}

export default PinboardTab;
