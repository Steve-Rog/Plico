import type { FC, MouseEvent, RefObject } from "react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import {
  createClipboardGroup,
  deleteClipboardGroup,
  openPreferenceWithHighlight,
  updateClipboardGroup,
} from "@/commands";
import ClipboardGroupModal from "@/components/ClipboardGroupModal";
import Dropdown from "@/components/Dropdown";
import KeyHint from "@/components/KeyHint";
import {
  isTypeFilter,
  TYPE_FILTER_OPTIONS,
  type TypeFilterOption,
} from "@/constants/typeFilters";
import { useClipboardGroups } from "@/hooks/useClipboardGroups";
import { useKeyboardEvent } from "@/hooks/useKeyboardEvent";
import { useShelfShortcuts } from "@/hooks/useShelfShortcuts";
import { clipboardViewState } from "@/stores/clipboardView";
import { settingsState } from "@/stores/settings";
import { registerShelfDialog } from "@/stores/shelfDialog";
import type {
  ClipboardGroupIcon as ClipboardGroupIconValue,
  ClipboardGroupInput,
  ClipboardGroupRecord,
  ClipboardRange,
  ClipboardTypeFilter,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isEditableElement } from "@/utils/editableTarget";
import { getModalApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import { usePinboardDropTargets } from "../../hooks/usePinboardDropTargets";
import { usePinboardOverflow } from "../../hooks/usePinboardOverflow";
import {
  buildMoreMenuGroupKey,
  getAdjacentCategory,
  parseMoreMenuGroupId,
  selectAdjacentCustomGroup,
} from "../../lib/groupNavigation";
import { resolveGroupKey } from "../../lib/shelfKeymap";
import { GROUP_BUTTON_CLASS, getSelectedClasses } from "./classes";
import FilterButton from "./FilterButton";
import {
  buildCreateMenuItems,
  buildGroupActionMenuItems,
  buildMoreMenuItems,
  GROUP_MENU_ACTION,
  MORE_MENU_ACTION,
  parseGroupMenuAction,
  parseMoreMenuAction,
} from "./menus";
import PinboardTab from "./PinboardTab";

type GroupModalMode = "create" | "edit";

interface RangeGroupOption {
  labelKey: string;
  value: ClipboardRange;
  icon: ClipboardGroupIconValue;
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

const CUSTOM_GROUPS_SETTING_ID = "organizing.customGroups";

/**
 * Filter bar below the header: built-in type groups + custom pinboards.
 */
const Group: FC = () => {
  const { t } = useTranslation(["clipboard", "common"]);
  const { category, groupId, range } = useSnapshot(clipboardViewState);
  // In the bottom shelf Left/Right navigate cards, so they must not switch categories.
  const isShelf =
    useSnapshot(settingsState).clipboard.window.position === "bottom";
  const shelfShortcuts = useShelfShortcuts();

  const [modalOpen, setModalOpen] = useState(false);
  const [modalMode, setModalMode] = useState<GroupModalMode>("create");
  const [editingGroup, setEditingGroup] = useState<ClipboardGroupRecord | null>(
    null,
  );
  const contextGroupRef = useRef<ClipboardGroupRecord | null>(null);
  const deleteGroupRef = useRef<ClipboardGroupRecord | null>(null);
  // `handleGroupsLoaded` runs only after an awaited load, when `scheduleCountUpdate` below exists.
  const customGroups = useClipboardGroups(handleGroupsLoaded);
  const visibleCustomGroups = customGroups.filter((record) => {
    return !record.isHidden;
  });
  const {
    customGroupAnchorRef,
    scheduleCountUpdate,
    toolbarRef,
    visibleCount,
  } = usePinboardOverflow(visibleCustomGroups.length);
  const { getDropClasses, getDropHandlers } = usePinboardDropTargets();
  const inlineCustomGroups = visibleCustomGroups.slice(0, visibleCount);
  const overflowCustomGroups = visibleCustomGroups.slice(visibleCount);

  /**
   * After each pinboard load: measure the overflow once the DOM has the new tabs, and leave a
   * pinboard that no longer exists.
   */
  function handleGroupsLoaded(groups: ClipboardGroupRecord[]) {
    scheduleCountUpdate(
      groups.filter((record) => {
        return !record.isHidden;
      }).length,
    );
    ensureSelectedGroupStillExists(groups);
  }

  /**
   * Switches the range; exactly one range is always selected.
   */
  const selectRange = (value: ClipboardRange) => {
    clipboardViewState.copyOrder = false;
    clipboardViewState.range = value;
  };

  /**
   * Quick type icon: same state as the type chip in the search bar; clicking the active one clears it.
   */
  const toggleCategory = (value: ClipboardTypeFilter) => {
    clipboardViewState.copyOrder = false;
    clipboardViewState.category =
      clipboardViewState.category === value ? null : value;
  };

  /**
   * Switches to a custom pinboard; clicking the current one again deselects it.
   */
  const toggleCustomGroup = (id: string) => {
    clipboardViewState.copyOrder = false;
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
    const target = event.target;
    const action = resolveGroupKey(event, {
      editableTarget: isEditableElement(target),
      // Typing in a text field (note or text editor) never switches range, type or pinboard; the
      // shelf search box is the exception.
      ignoredTarget:
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLInputElement &&
          !target.dataset.allowGlobalKeyboard),
      isMac,
      isShelf,
      rangeLetter: shelfShortcuts.toggleRange.toLowerCase(),
    });
    if (!action) return;

    event.preventDefault();

    if (action.id === "toggleRange") {
      toggleRange();
      return;
    }

    if (action.id === "switchCategory") {
      selectAdjacentCategory(action.direction);
      return;
    }

    const nextGroupId = selectAdjacentCustomGroup(
      visibleCustomGroups,
      groupId,
      action.reverse,
    );

    if (!nextGroupId) return;

    toggleCustomGroup(nextGroupId);
  };

  useKeyboardEvent("keydown", handleKeyDown);

  /**
   * Cycles between all / favorites without touching the category and pinboard filters.
   */
  const toggleRange = () => {
    selectRange(clipboardViewState.range === "all" ? "favorite" : "all");
  };

  /**
   * Arrow keys cycle through the fixed categories; with none selected, starts from the end the
   * arrow points to.
   */
  const selectAdjacentCategory = (direction: -1 | 1) => {
    const options = TYPE_FILTER_OPTIONS.map((option) => {
      return option.value;
    });

    clipboardViewState.copyOrder = false;
    clipboardViewState.category = getAdjacentCategory(
      options,
      clipboardViewState.category,
      direction,
    );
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

    const closeDialog = registerShelfDialog();

    getModalApi().confirm({
      afterClose: closeDialog,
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
          className={cn(
            GROUP_BUTTON_CLASS,
            getSelectedClasses(moreButtonSelected),
          )}
          type="button"
        >
          <KeyHint
            hintKey={shelfShortcuts.createGroup}
            onKeyPress={handleCreateGroupAction}
          >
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
            GROUP_BUTTON_CLASS,
            "text-ant-secondary hover:bg-ant-fill-tertiary",
          )}
          onClick={handleCreateGroupAction}
          type="button"
        >
          <KeyHint
            hintKey={shelfShortcuts.createGroup}
            onKeyPress={handleCreateGroupAction}
          >
            <i aria-hidden className="i-lucide:plus text-sm!" />
          </KeyHint>
        </button>
      </Dropdown>
    );
  };

  /**
   * Renders a range button.
   */
  const renderRangeButton = (option: RangeGroupOption) => {
    const { icon, labelKey, value } = option;
    const nextRange =
      range === "all" ? "favorite" : range === "favorite" ? "all" : void 0;
    const isFavorite = value === "favorite";

    return (
      <FilterButton
        dropClassName={isFavorite ? getDropClasses("favorite") : void 0}
        dropHandlers={
          isFavorite ? getDropHandlers({ kind: "favorite" }) : void 0
        }
        icon={icon}
        key={`range:${value}`}
        label={t(`clipboard:${labelKey}`)}
        onClick={handleGroupClick}
        selected={range === value}
        showShortcutHint={nextRange === value}
        type="range"
        value={value}
      />
    );
  };

  /**
   * Renders one quick type icon.
   */
  const renderTypeButton = (option: TypeFilterOption) => {
    const { icon, value } = option;

    return (
      <FilterButton
        icon={icon}
        key={`category:${value}`}
        label={t(`clipboard:filters.types.${value}`)}
        onClick={handleGroupClick}
        selected={category === value}
        type="category"
        value={value}
      />
    );
  };

  /**
   * Renders one inline custom pinboard.
   */
  const renderPinboardTab = (record: ClipboardGroupRecord) => {
    return (
      <PinboardTab
        dropClassName={getDropClasses(`pinboard:${record.id}`)}
        dropHandlers={getDropHandlers({ groupId: record.id, kind: "pinboard" })}
        isShelf={isShelf}
        key={record.id}
        menuItems={groupMenuItems}
        onClick={handleGroupClick}
        onContextMenu={handleCustomGroupContextMenu}
        onMenuClick={handleGroupMenuClick}
        record={record}
        selected={groupId === record.id}
      />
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
            {inlineCustomGroups.map(renderPinboardTab)}
          </div>
        )}

        {renderMoreButton()}
        {renderCreateButton()}
      </div>

      <ClipboardGroupModal
        compact={isShelf}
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
 * Whether a string is a range value.
 */
function isRangeGroup(value: unknown): value is ClipboardRange {
  return RANGE_GROUP_OPTIONS.some((option) => {
    return option.value === value;
  });
}

/**
 * When the selected pinboard is deleted, hidden or gone, go back to all: a hidden pinboard has no
 * tab, so it must not keep filtering the list.
 */
function ensureSelectedGroupStillExists(groups: ClipboardGroupRecord[]) {
  const selectedGroupId = clipboardViewState.groupId;
  if (!selectedGroupId) return;

  const exists = groups.some((record) => {
    return record.id === selectedGroupId && !record.isHidden;
  });
  if (exists) return;

  clipboardViewState.groupId = null;
}

export default Group;
