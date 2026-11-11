import { useMount, useUnmount } from "ahooks";
import type { TFunction } from "i18next";
import type {
  CSSProperties,
  Dispatch,
  DragEvent,
  FC,
  MouseEvent,
  RefObject,
  SetStateAction,
} from "react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  createClipboardGroup,
  deleteClipboardGroup,
  listClipboardGroups,
  openPreferenceWithHighlight,
  updateClipboardGroup,
} from "@/commands";
import ClipboardGroupIcon from "@/components/ClipboardGroupIcon";
import ClipboardGroupModal from "@/components/ClipboardGroupModal";
import Dropdown, { type DropdownMenuItems } from "@/components/Dropdown";
import KeyHint from "@/components/KeyHint";
import Tooltip from "@/components/Tooltip";
import { TAURI_EVENT } from "@/constants/events";
import {
  isTypeFilter,
  TYPE_FILTER_OPTIONS,
  type TypeFilterOption,
} from "@/constants/typeFilters";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { useTauriListen } from "@/hooks/useTauriListen";
import { clipboardViewState } from "@/stores/clipboardView";
import { dragState } from "@/stores/dragState";
import { settingsState } from "@/stores/settings";
import type {
  ClipboardGroupIcon as ClipboardGroupIconValue,
  ClipboardGroupInput,
  ClipboardGroupRecord,
  ClipboardRange,
  ClipboardTypeFilter,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { getModalApi } from "@/utils/feedback";
import { isWin } from "@/utils/is";
import {
  type DragEndedPayload,
  type DragPoint,
  type DropTarget,
  dispatchCardDropped,
  dropTargetKey,
  findDropTarget,
} from "../dropTarget";

type GroupModalMode = "create" | "edit";
type MoreMenuAction = "manageGroups" | "newGroup";
type GroupMenuAction = "delete" | "edit" | "hide";
type MoreMenuGroupKey = `group:${string}`;

interface RangeGroupOption {
  labelKey: string;
  value: ClipboardRange;
  icon: ClipboardGroupIconValue;
}

interface OverflowGroupMenuLabelProps {
  menuItems: DropdownMenuItems;
  onContext: (record: ClipboardGroupRecord) => void;
  onMenuClick: (info: { key: string }) => void;
  record: ClipboardGroupRecord;
}

interface GroupSeparatorProps {
  separatorRef?: RefObject<HTMLSpanElement | null>;
}

const RANGE_GROUP_OPTIONS: RangeGroupOption[] = [
  { icon: "i-lets-icons:widget", labelKey: "groups.all", value: "all" },
  {
    icon: "i-lets-icons:star",
    labelKey: "groups.favorite",
    value: "favorite",
  },
];

const GROUP_MENU_ACTION = {
  DELETE: "delete",
  EDIT: "edit",
  HIDE: "hide",
} as const satisfies Record<string, GroupMenuAction>;

const MORE_MENU_ACTION = {
  MANAGE_GROUPS: "manageGroups",
  NEW_GROUP: "newGroup",
} as const satisfies Record<string, MoreMenuAction>;

const CUSTOM_GROUPS_SETTING_ID = "organizing.customGroups";

const GROUP_BUTTON_BASE_CLASS =
  "flex size-7 shrink-0 cursor-pointer items-center justify-center rounded-2 border-0 bg-transparent p-0 transition-[color,background-color,box-shadow,transform] duration-150 ease-out motion-reduce:transition-none";
const GROUP_ICON_BUTTON_CLASS = GROUP_BUTTON_BASE_CLASS;
/** Paste-style pinboard tab: color dot + name. */
const SHELF_TAB_CLASS =
  "flex h-8 shrink-0 cursor-pointer items-center gap-2 rounded-full border-0 bg-transparent px-3.5 text-sm transition-[color,background-color,box-shadow,transform] duration-150 ease-out motion-reduce:transition-none";
/**
 * Drop-state color of a pinboard tab: its own color, so the tab fills with it while a card hovers.
 */
const getDropColorStyle = (color: string | null | undefined) => {
  if (!color) return void 0;

  return { "--drop-color": color } as CSSProperties;
};

/** Length of the bounce played on a tab right after a card is dropped on it (global.scss). */
const DROP_LANDED_MS = 450;
const GROUP_BUTTON_WIDTH = 28;
const GROUP_BUTTON_GAP = 4;
const GROUP_SEPARATOR_MARGIN = 4;

/**
 * Filter bar below the header: built-in type groups + custom pinboards.
 */
const Group: FC = () => {
  const { t } = useTranslation(["clipboard", "common"]);
  const { category, groupId, range } = useSnapshot(clipboardViewState);
  // In the bottom shelf Left/Right navigate cards, so they must not switch categories.
  const isShelf =
    useSnapshot(settingsState).clipboard.window.position === "bottom";

  const [customGroups, setCustomGroups] = useState<ClipboardGroupRecord[]>([]);
  const [modalOpen, setModalOpen] = useState(false);
  // Pinboard tab (or Preferiti) under a card being dragged; highlighted while the drag runs.
  const [dropHoverKey, setDropHoverKey] = useState<string | null>(null);
  // Target that just received a card: plays a short "landed" bounce.
  const [landedKey, setLandedKey] = useState<string | null>(null);
  const landedTimerRef = useRef<number | undefined>(void 0);
  const { itemId: dragItemId } = useSnapshot(dragState);
  const isDragging = dragItemId !== null;
  const [modalMode, setModalMode] = useState<GroupModalMode>("create");
  const [visibleCustomGroupCount, setVisibleCustomGroupCount] = useState(
    Number.POSITIVE_INFINITY,
  );
  const [editingGroup, setEditingGroup] = useState<ClipboardGroupRecord | null>(
    null,
  );
  const toolbarRef = useRef<HTMLDivElement>(null);
  const customGroupAnchorRef = useRef<HTMLSpanElement>(null);
  const contextGroupRef = useRef<ClipboardGroupRecord | null>(null);
  const deleteGroupRef = useRef<ClipboardGroupRecord | null>(null);

  const visibleCustomGroups = customGroups.filter((record) => {
    return !record.isHidden;
  });
  const inlineCustomGroups = visibleCustomGroups.slice(
    0,
    visibleCustomGroupCount,
  );
  const overflowCustomGroups = visibleCustomGroups.slice(
    visibleCustomGroupCount,
  );

  /**
   * Fetches the custom pinboards from Rust.
   */
  const loadGroups = async () => {
    const groups = await listClipboardGroups();

    setCustomGroups(groups);
    scheduleVisibleCustomGroupCountUpdate(
      toolbarRef,
      customGroupAnchorRef,
      setVisibleCustomGroupCount,
      groups.filter((record) => {
        return !record.isHidden;
      }).length,
    );
    ensureSelectedGroupStillExists(groups);
  };

  /**
   * Fetches the pinboards on first mount.
   */
  useMount(() => {
    void loadGroups();
  });

  /**
   * Refreshes the local list after another window or a command changed the pinboards.
   */
  const handleGroupsUpdated = () => {
    void loadGroups();
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED, handleGroupsUpdated);

  /**
   * Measures the overflow again when the container size changes.
   */
  useEffect(() => {
    const toolbar = toolbarRef.current;
    const customAnchor = customGroupAnchorRef.current;
    if (!toolbar || !customAnchor) return;

    const updateVisibleCustomGroupCount = () => {
      commitVisibleCustomGroupCount(
        toolbar,
        customAnchor,
        setVisibleCustomGroupCount,
        visibleCustomGroups.length,
      );
    };

    const observer = new ResizeObserver(updateVisibleCustomGroupCount);
    observer.observe(toolbar);
    updateVisibleCustomGroupCount();

    return () => {
      observer.disconnect();
    };
  }, [visibleCustomGroups.length]);

  /**
   * Plays the short "landed" bounce on the tab a card was just dropped on.
   */
  const playLanded = (key: string) => {
    window.clearTimeout(landedTimerRef.current);
    setLandedKey(key);
    landedTimerRef.current = window.setTimeout(() => {
      setLandedKey(null);
    }, DROP_LANDED_MS);
  };

  // macOS: the native drag does not reach the page, so the pointer position comes from Rust.
  useTauriListen<DragPoint>(TAURI_EVENT.DRAG_OUT_MOVED, (event) => {
    if (isWin) return;

    // A last move event can arrive after the drag ended; it must not light a tab up again.
    if (dragState.itemId === null) return;

    const { inside, x, y } = event.payload;

    setDropHoverKey(inside ? dropTargetKey(findDropTarget(x, y)) : null);
  });

  useTauriListen<DragEndedPayload>(TAURI_EVENT.DRAG_OUT_ENDED, (event) => {
    const { inside, x, y } = event.payload;

    dragState.itemId = null;
    setDropHoverKey(null);
    if (isWin) return;

    const landed = inside ? dropTargetKey(findDropTarget(x, y)) : null;
    if (landed) playLanded(landed);
  });

  useUnmount(() => {
    window.clearTimeout(landedTimerRef.current);
  });

  /**
   * Windows: the OS drag loop blocks the main thread, so events sent from Rust only reach the page
   * after the drop. The tabs therefore use the browser's own drag events, which arrive live and
   * also make the cursor show "copy" instead of "not allowed".
   */
  const getDropHandlers = (target: DropTarget) => {
    if (!isWin) return {};

    const key = dropTargetKey(target) ?? "";

    const handleDragOver = (event: DragEvent<HTMLElement>) => {
      if (dragState.itemId === null) return;

      event.preventDefault();
      event.dataTransfer.dropEffect = "copy";
      setDropHoverKey(key);
    };

    const handleDragLeave = (event: DragEvent<HTMLElement>) => {
      const next = event.relatedTarget;
      if (next instanceof Node && event.currentTarget.contains(next)) return;

      setDropHoverKey((current) => {
        return current === key ? null : current;
      });
    };

    const handleDrop = (event: DragEvent<HTMLElement>) => {
      const { itemId } = dragState;
      if (itemId === null) return;

      event.preventDefault();
      setDropHoverKey(null);
      playLanded(key);
      dispatchCardDropped({ itemId, target });
    };

    return {
      onDragEnter: handleDragOver,
      onDragLeave: handleDragLeave,
      onDragOver: handleDragOver,
      onDrop: handleDrop,
    };
  };

  /**
   * CSS classes of a drop target: dashed hint while a card is dragged, filled when the pointer is
   * over it, a bounce right after the drop.
   */
  const getDropClasses = (key: string) => {
    return cn({
      "drop-hover": dropHoverKey === key,
      "drop-landed": landedKey === key,
      "drop-zone": isDragging && dropHoverKey !== key,
    });
  };

  /**
   * Switches the range; exactly one range is always selected.
   */
  const selectRange = (value: ClipboardRange) => {
    clipboardViewState.range = value;
  };

  /**
   * Quick type icon: same state as the type chip in the search bar; clicking the active one clears it.
   */
  const toggleCategory = (value: ClipboardTypeFilter) => {
    clipboardViewState.category =
      clipboardViewState.category === value ? null : value;
  };

  /**
   * Switches to a custom pinboard; clicking the current one again deselects it.
   */
  const toggleCustomGroup = (id: string) => {
    clipboardViewState.groupId = clipboardViewState.groupId === id ? null : id;
  };

  /**
   * A pinboard button click switches the filter from its data attributes.
   */
  const handleGroupClick = (event: MouseEvent<HTMLButtonElement>) => {
    const type = event.currentTarget.dataset.type;
    const value = event.currentTarget.dataset.value;
    const nextGroupId = event.currentTarget.dataset.groupId;

    if (nextGroupId) {
      toggleCustomGroup(nextGroupId);
      return;
    }

    if (type === "range" && isRangeGroup(value)) {
      selectRange(value);
      return;
    }

    if (type === "category" && isTypeFilter(value)) {
      toggleCategory(value);
    }
  };

  /**
   * Remembers which pinboard the context menu is for.
   */
  const handleCustomGroupContextMenu = (
    event: MouseEvent<HTMLButtonElement>,
  ) => {
    const nextGroupId = event.currentTarget.dataset.groupId;
    if (!nextGroupId) return;

    contextGroupRef.current =
      customGroups.find((record) => {
        return record.id === nextGroupId;
      }) ?? null;
  };

  /**
   * Filter bar shortcuts: Cmd/Ctrl+Q switches the range, left/right the category, Tab / Shift+Tab
   * cycles through the visible pinboards only.
   */
  const handleKeyDown = (event: KeyboardEvent) => {
    // Typing in a text field (search, note or text editor) never switches range, type or pinboard.
    const target = event.target;
    if (
      target instanceof HTMLTextAreaElement ||
      (target instanceof HTMLInputElement &&
        !target.dataset.allowGlobalKeyboard)
    ) {
      return;
    }

    const eventModifierPressed = event.metaKey || event.ctrlKey;

    if (eventModifierPressed && event.key.toLowerCase() === "q") {
      event.preventDefault();
      toggleRange();

      return;
    }

    if (
      !isShelf &&
      (event.key === "ArrowLeft" || event.key === "ArrowRight") &&
      !shouldUseNativeHorizontalNavigation(event)
    ) {
      event.preventDefault();
      selectAdjacentCategory(event.key === "ArrowLeft" ? -1 : 1);

      return;
    }

    if (event.key !== "Tab") return;

    event.preventDefault();

    const nextGroupId = selectAdjacentCustomGroup(
      visibleCustomGroups,
      groupId,
      event.shiftKey,
    );

    if (!nextGroupId) return;

    toggleCustomGroup(nextGroupId);
  };

  useKeyboardEvent("keydown", handleKeyDown);

  /**
   * Cycles between all / favorites without touching the category and pinboard filters.
   */
  const toggleRange = () => {
    clipboardViewState.range =
      clipboardViewState.range === "all" ? "favorite" : "all";
  };

  /**
   * Arrow keys cycle through the fixed categories; with none selected, starts from the end the
   * arrow points to.
   */
  const selectAdjacentCategory = (direction: -1 | 1) => {
    const options = TYPE_FILTER_OPTIONS.map((option) => {
      return option.value;
    });
    const currentCategory = clipboardViewState.category;
    const current = currentCategory ? options.indexOf(currentCategory) : -1;
    const startIndex = direction === 1 ? -1 : options.length;
    const nextIndex =
      (current === -1 ? startIndex + direction : current + direction) %
      options.length;
    const normalizedIndex = (nextIndex + options.length) % options.length;

    clipboardViewState.category = options[normalizedIndex];
  };

  /**
   * Opens the new-pinboard dialog.
   */
  const openCreateModal = () => {
    setModalMode("create");
    setEditingGroup(null);
    setModalOpen(true);
  };

  /**
   * Opens the edit-pinboard dialog.
   */
  const openEditModal = (record: ClipboardGroupRecord) => {
    setModalMode("edit");
    setEditingGroup(record);
    setModalOpen(true);
  };

  /**
   * Closes the new / edit pinboard dialog.
   */
  const closeModal = () => {
    setModalOpen(false);
    setEditingGroup(null);
  };

  /**
   * Saves the pinboard dialog.
   */
  const handleModalSubmit = async (input: ClipboardGroupInput) => {
    if (modalMode === "create") {
      await createClipboardGroup(input);
      closeModal();
      return;
    }

    if (!editingGroup) return;

    await updateClipboardGroup(editingGroup.id, input);
    closeModal();
  };

  /**
   * Runs a custom pinboard context-menu action.
   */
  const handleGroupMenuClick = (info: { key: string }) => {
    const record = contextGroupRef.current;
    if (!record) return;

    const action = parseGroupMenuAction(info.key);
    if (!action) return;

    if (action === GROUP_MENU_ACTION.EDIT) {
      openEditModal(record);
      return;
    }

    if (action === GROUP_MENU_ACTION.HIDE) {
      void updateClipboardGroup(record.id, {
        color: record.color,
        icon: record.icon,
        isHidden: true,
        name: record.name,
      });
      return;
    }

    if (action === GROUP_MENU_ACTION.DELETE) {
      requestDeleteGroup(record);
    }
  };

  /**
   * Runs "new pinboard".
   */
  const handleCreateGroupAction = () => {
    openCreateModal();
  };

  /**
   * Opens Preferences on the pinboard management setting.
   */
  const openGroupPreference = async () => {
    await openPreferenceWithHighlight(CUSTOM_GROUPS_SETTING_ID);
  };

  /**
   * Runs a "more" menu action: new / manage pinboards, or switch to an overflowing pinboard.
   */
  const handleMoreMenuClick = async (info: { key: string }) => {
    const action = parseMoreMenuAction(info.key);
    if (action === MORE_MENU_ACTION.NEW_GROUP) {
      handleCreateGroupAction();
      return;
    }

    if (action === MORE_MENU_ACTION.MANAGE_GROUPS) {
      await openGroupPreference();
      return;
    }

    const id = parseMoreMenuGroupId(info.key);
    if (!id) return;

    toggleCustomGroup(id);
  };

  /**
   * Shows the delete confirmation.
   */
  const requestDeleteGroup = (record: ClipboardGroupRecord) => {
    deleteGroupRef.current = record;

    getModalApi().confirm({
      centered: true,
      content: (
        <span className="text-ant-secondary text-sm">
          {t("clipboard:groups.deleteConfirmDescription", {
            group: record.name,
          })}
        </span>
      ),
      okButtonProps: { danger: true },
      okText: t("common:actions.delete"),
      onOk: confirmDeleteGroup,
      title: t("clipboard:groups.delete"),
    });
  };

  /**
   * Confirms deleting the pending pinboard.
   */
  const confirmDeleteGroup = async () => {
    const record = deleteGroupRef.current;
    if (!record) return;

    await deleteClipboardGroup(record.id);

    if (clipboardViewState.groupId === record.id) {
      clipboardViewState.groupId = null;
    }

    deleteGroupRef.current = null;
  };

  const groupMenuItems = buildGroupActionMenuItems(t);
  const createMenuItems = buildCreateMenuItems(t);

  /**
   * Remembers which pinboard the overflow menu's context menu is for.
   */
  const handleOverflowGroupContext = (record: ClipboardGroupRecord) => {
    contextGroupRef.current = record;
  };

  const moreMenuItems = buildMoreMenuItems(
    overflowCustomGroups,
    groupMenuItems,
    handleGroupMenuClick,
    handleOverflowGroupContext,
    t,
  );
  const moreMenuSelectedKeys = groupId ? [buildMoreMenuGroupKey(groupId)] : [];
  const moreButtonSelected = overflowCustomGroups.some((record) => {
    return record.id === groupId;
  });

  /**
   * Renders the overflow pinboard menu button.
   */
  const renderMoreButton = () => {
    if (overflowCustomGroups.length === 0) return null;

    return (
      <Dropdown
        menu={{
          items: moreMenuItems,
          onClick: handleMoreMenuClick,
          selectedKeys: moreMenuSelectedKeys,
        }}
        tooltip={t("clipboard:groups.more")}
        trigger={["click"]}
      >
        <button
          className={cn(GROUP_BUTTON_BASE_CLASS, {
            "shelf-pill-active text-ant-text": moreButtonSelected,
            "text-ant-secondary hover:bg-ant-fill-tertiary":
              !moreButtonSelected,
          })}
          type="button"
        >
          <KeyHint hintKey="N" onKeyPress={handleCreateGroupAction}>
            <i aria-hidden className="i-lucide:more-horizontal text-sm!" />
          </KeyHint>
        </button>
      </Dropdown>
    );
  };

  /**
   * Renders the separate "new" button; with an overflow menu the menu's own "new" entry takes
   * over.
   */
  const renderCreateButton = () => {
    if (overflowCustomGroups.length > 0) return null;

    return (
      <Dropdown
        menu={{
          items: createMenuItems,
          onClick: handleMoreMenuClick,
        }}
        tooltip={t("clipboard:groups.add")}
        trigger={["contextMenu"]}
      >
        <button
          className={cn(
            GROUP_BUTTON_BASE_CLASS,
            "text-ant-secondary hover:bg-ant-fill-tertiary",
          )}
          onClick={handleCreateGroupAction}
          type="button"
        >
          <KeyHint hintKey="N" onKeyPress={handleCreateGroupAction}>
            <i aria-hidden className="i-lucide:plus text-sm!" />
          </KeyHint>
        </button>
      </Dropdown>
    );
  };

  /**
   * Renders a range button.
   */
  const renderRangeButton = ({ labelKey, value, icon }: RangeGroupOption) => {
    const selected = range === value;
    const nextRange =
      range === "all" ? "favorite" : range === "favorite" ? "all" : void 0;
    const showShortcutHint = nextRange === value;

    return renderFilterButton({
      icon,
      label: t(`clipboard:${labelKey}`),
      selected,
      showShortcutHint,
      type: "range",
      value,
    });
  };

  /**
   * Renders one quick type icon.
   */
  const renderTypeButton = ({ icon, value }: TypeFilterOption) => {
    return renderFilterButton({
      icon,
      label: t(`clipboard:filters.types.${value}`),
      selected: category === value,
      type: "category",
      value,
    });
  };

  /**
   * Renders one filter button.
   */
  const renderFilterButton = (options: {
    icon: ClipboardGroupIconValue;
    label: string;
    selected: boolean;
    showShortcutHint?: boolean;
    type: "category" | "range";
    value: ClipboardRange | ClipboardTypeFilter;
  }) => {
    const { icon, label, selected, showShortcutHint, type, value } = options;

    return (
      <Tooltip key={`${type}:${value}`} title={label}>
        <button
          className={cn(
            GROUP_ICON_BUTTON_CLASS,
            type === "range" &&
              value === "favorite" &&
              getDropClasses("favorite"),
            {
              "shelf-pill-active text-ant-text": selected,
              "text-ant-secondary hover:bg-ant-fill-tertiary": !selected,
            },
          )}
          data-type={type}
          data-value={value}
          {...(type === "range" && value === "favorite"
            ? getDropHandlers({ kind: "favorite" })
            : {})}
          onClick={handleGroupClick}
          type="button"
        >
          {showShortcutHint ? (
            <KeyHint hintKey="Q">
              <ClipboardGroupIcon icon={icon} selected={selected} />
            </KeyHint>
          ) : (
            <ClipboardGroupIcon icon={icon} selected={selected} />
          )}
        </button>
      </Tooltip>
    );
  };

  return (
    <>
      <div
        className={cn(
          "flex items-center gap-1",
          isShelf
            ? "order-2 min-w-0 flex-1 justify-center overflow-x-clip overflow-y-visible px-2"
            : "overflow-hidden px-3 pb-2",
        )}
        data-tauri-drag-region
        ref={toolbarRef}
      >
        {RANGE_GROUP_OPTIONS.map(renderRangeButton)}
        <GroupSeparator />
        {TYPE_FILTER_OPTIONS.map(renderTypeButton)}
        <GroupSeparator separatorRef={customGroupAnchorRef} />

        {inlineCustomGroups.length > 0 && (
          // Side padding and the matching negative margin leave room for the glow and the drop
          // outline, which the horizontal clip would otherwise cut off.
          <div className="-mx-2 flex min-w-0 shrink-0 items-center gap-1.5 overflow-x-clip overflow-y-visible px-2">
            {inlineCustomGroups.map((record) => {
              const selected = groupId === record.id;

              return (
                <Dropdown
                  key={record.id}
                  menu={{
                    items: groupMenuItems,
                    onClick: handleGroupMenuClick,
                  }}
                  tooltip={record.name}
                  trigger={["contextMenu"]}
                >
                  <button
                    className={
                      isShelf
                        ? cn(
                            SHELF_TAB_CLASS,
                            getDropClasses(`pinboard:${record.id}`),
                            {
                              "shelf-pill-active text-ant-text": selected,
                              "text-ant-secondary hover:bg-ant-fill-tertiary":
                                !selected,
                            },
                          )
                        : cn(
                            GROUP_ICON_BUTTON_CLASS,
                            getDropClasses(`pinboard:${record.id}`),
                            {
                              "shelf-pill-active text-ant-text": selected,
                              "text-ant-secondary hover:bg-ant-fill-tertiary":
                                !selected,
                            },
                          )
                    }
                    data-group-id={record.id}
                    {...getDropHandlers({
                      groupId: record.id,
                      kind: "pinboard",
                    })}
                    onClick={handleGroupClick}
                    onContextMenu={handleCustomGroupContextMenu}
                    style={getDropColorStyle(record.color)}
                    type="button"
                  >
                    {isShelf ? (
                      <>
                        <span
                          className="size-3 shrink-0 rounded-full bg-ant-fill"
                          style={
                            record.color ? { background: record.color } : void 0
                          }
                        />
                        <span className="max-w-32 truncate">{record.name}</span>
                      </>
                    ) : (
                      <ClipboardGroupIcon
                        icon={record.icon}
                        selected={selected}
                      />
                    )}
                  </button>
                </Dropdown>
              );
            })}
          </div>
        )}

        {renderMoreButton()}
        {renderCreateButton()}
      </div>

      <ClipboardGroupModal
        group={editingGroup}
        mode={modalMode}
        onCancel={closeModal}
        onSubmit={handleModalSubmit}
        open={modalOpen}
      />
    </>
  );
};

/**
 * Separates the range, category and custom pinboard sections.
 */
const GroupSeparator: FC<GroupSeparatorProps> = (props) => {
  const { separatorRef } = props;

  return (
    <span
      aria-hidden
      className="mx-1 h-4 w-px shrink-0 bg-ant-split"
      ref={separatorRef}
    />
  );
};

/**
 * A pinboard row in the overflow menu: left click selects it, right click opens the same
 * pinboard menu.
 */
const OverflowGroupMenuLabel: FC<OverflowGroupMenuLabelProps> = (props) => {
  const { menuItems, onContext, onMenuClick, record } = props;

  const handleContextMenu = () => {
    onContext(record);
  };

  return (
    <Dropdown
      menu={{
        items: menuItems,
        onClick: onMenuClick,
      }}
      trigger={["contextMenu"]}
    >
      <span
        className="flex min-w-28 items-center gap-2"
        onContextMenu={handleContextMenu}
        role="menuitem"
        tabIndex={-1}
      >
        <ClipboardGroupIcon icon={record.icon} inheritColor />
        <span>{record.name}</span>
      </span>
    </Dropdown>
  );
};

/**
 * Commits the visible pinboard count on the next frame; after pinboard data changes, waits for
 * the DOM before measuring.
 */
function scheduleVisibleCustomGroupCountUpdate(
  toolbarRef: RefObject<HTMLDivElement | null>,
  customAnchorRef: RefObject<HTMLSpanElement | null>,
  setVisibleCustomGroupCount: Dispatch<SetStateAction<number>>,
  groupCount: number,
) {
  requestAnimationFrame(() => {
    commitVisibleCustomGroupCount(
      toolbarRef.current,
      customAnchorRef.current,
      setVisibleCustomGroupCount,
      groupCount,
    );
  });
}

/**
 * Writes the visible pinboard count from the width available to the pinboard bar.
 */
function commitVisibleCustomGroupCount(
  toolbar: HTMLDivElement | null,
  customAnchor: HTMLSpanElement | null,
  setVisibleCustomGroupCount: Dispatch<SetStateAction<number>>,
  groupCount: number,
) {
  const rawCapacity =
    toolbar && customAnchor
      ? computeCustomGroupCapacity(toolbar, customAnchor)
      : groupCount;
  const visibleCount = Math.min(groupCount, rawCapacity);

  setVisibleCustomGroupCount((current) => {
    if (current === visibleCount) return current;

    return visibleCount;
  });
}

/**
 * How many custom pinboards fit in the bar's remaining width.
 */
function computeCustomGroupCapacity(
  toolbar: HTMLDivElement,
  customAnchor: HTMLSpanElement,
) {
  const toolbarRect = toolbar.getBoundingClientRect();
  const customRect = customAnchor.getBoundingClientRect();
  const customStart =
    customRect.right -
    toolbarRect.left +
    GROUP_SEPARATOR_MARGIN +
    GROUP_BUTTON_GAP;
  const actionSlotWidth = GROUP_BUTTON_GAP + GROUP_BUTTON_WIDTH;
  const availableWidth = Math.max(
    0,
    toolbar.clientWidth - customStart - actionSlotWidth,
  );

  return Math.max(
    0,
    Math.floor(
      (availableWidth + GROUP_BUTTON_GAP) /
        (GROUP_BUTTON_WIDTH + GROUP_BUTTON_GAP),
    ),
  );
}

/**
 * Builds the custom pinboard context menu; inline pinboards and overflow-menu pinboards share it.
 */
function buildGroupActionMenuItems(
  t: TFunction<["clipboard", "common"]>,
): DropdownMenuItems {
  return [
    {
      icon: "i-lucide:pencil",
      key: GROUP_MENU_ACTION.EDIT,
      label: t("clipboard:groups.edit"),
    },
    {
      icon: "i-lucide:eye-off",
      key: GROUP_MENU_ACTION.HIDE,
      label: t("clipboard:groups.hide"),
    },
    { type: "divider" },
    {
      danger: true,
      icon: "i-lucide:trash-2",
      key: GROUP_MENU_ACTION.DELETE,
      label: t("clipboard:groups.delete"),
    },
  ];
}

/**
 * Builds the "new" button context menu; left click still creates, right click offers management.
 */
function buildCreateMenuItems(
  t: TFunction<["clipboard", "common"]>,
): DropdownMenuItems {
  return [
    {
      icon: "i-lucide:settings-2",
      key: MORE_MENU_ACTION.MANAGE_GROUPS,
      label: t("clipboard:groups.manage"),
    },
  ];
}

/**
 * Builds the "more" menu items: new / manage entries + quick entries for overflowing pinboards.
 */
function buildMoreMenuItems(
  groups: ClipboardGroupRecord[],
  groupMenuItems: DropdownMenuItems,
  onGroupMenuClick: (info: { key: string }) => void,
  onGroupContext: (record: ClipboardGroupRecord) => void,
  t: TFunction<["clipboard", "common"]>,
): DropdownMenuItems {
  const groupItems = groups.map((record) => {
    return {
      key: buildMoreMenuGroupKey(record.id),
      label: (
        <OverflowGroupMenuLabel
          menuItems={groupMenuItems}
          onContext={onGroupContext}
          onMenuClick={onGroupMenuClick}
          record={record}
        />
      ),
    };
  });

  if (groupItems.length === 0) {
    return [
      {
        icon: "i-lucide:plus",
        key: MORE_MENU_ACTION.NEW_GROUP,
        label: t("clipboard:groups.add"),
      },
      {
        icon: "i-lucide:settings-2",
        key: MORE_MENU_ACTION.MANAGE_GROUPS,
        label: t("clipboard:groups.manage"),
      },
    ];
  }

  return [
    ...groupItems,
    { type: "divider" },
    {
      icon: "i-lucide:plus",
      key: MORE_MENU_ACTION.NEW_GROUP,
      label: t("clipboard:groups.add"),
    },
    {
      icon: "i-lucide:settings-2",
      key: MORE_MENU_ACTION.MANAGE_GROUPS,
      label: t("clipboard:groups.manage"),
    },
  ];
}

/**
 * Parses a custom pinboard context-menu action.
 */
function parseGroupMenuAction(key: string): GroupMenuAction | null {
  const actions = Object.values(GROUP_MENU_ACTION);
  if (!actions.includes(key as GroupMenuAction)) return null;

  return key as GroupMenuAction;
}

/**
 * Parses a "more" menu action.
 */
function parseMoreMenuAction(key: string): MoreMenuAction | null {
  const actions = Object.values(MORE_MENU_ACTION);
  if (!actions.includes(key as MoreMenuAction)) return null;

  return key as MoreMenuAction;
}

/**
 * Builds a pinboard key in the "more" menu.
 */
function buildMoreMenuGroupKey(id: string): MoreMenuGroupKey {
  return `group:${id}`;
}

/**
 * Parses the custom pinboard id from a "more" menu key.
 */
function parseMoreMenuGroupId(key: string) {
  if (!key.startsWith("group:")) return null;

  return key.slice("group:".length);
}

/**
 * Whether a string is a range value.
 */
function isRangeGroup(value: unknown): value is ClipboardRange {
  return RANGE_GROUP_OPTIONS.some((option) => {
    return option.value === value;
  });
}

/**
 * Cycles through the visible pinboards; with none selected, forward takes the first, backward
 * the last.
 */
function selectAdjacentCustomGroup(
  groups: ClipboardGroupRecord[],
  groupId: string | null,
  reverse: boolean,
) {
  if (groups.length === 0) return null;

  const currentIndex = groupId
    ? groups.findIndex((record) => {
        return record.id === groupId;
      })
    : -1;

  if (reverse) {
    if (currentIndex === -1) return groups[groups.length - 1]?.id ?? null;

    return (
      groups[(currentIndex - 1 + groups.length) % groups.length]?.id ?? null
    );
  }

  if (currentIndex === -1) return groups[0]?.id ?? null;

  return groups[(currentIndex + 1) % groups.length]?.id ?? null;
}

/**
 * Whether left/right should be left to an input's native caret movement.
 */
function shouldUseNativeHorizontalNavigation(event: KeyboardEvent) {
  const target = event.target;
  if (!(target instanceof HTMLElement)) return false;

  const tagName = target.tagName.toLowerCase();
  if (target.isContentEditable) return true;

  return tagName === "input" || tagName === "textarea";
}

/**
 * When the selected pinboard is deleted or gone, go back to all.
 */
function ensureSelectedGroupStillExists(groups: ClipboardGroupRecord[]) {
  const selectedGroupId = clipboardViewState.groupId;
  if (!selectedGroupId) return;

  const exists = groups.some((record) => {
    return record.id === selectedGroupId;
  });
  if (exists) return;

  clipboardViewState.groupId = null;
}

export default Group;
