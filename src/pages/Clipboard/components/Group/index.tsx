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
import {
  clearViewFilter,
  clipboardViewState,
  getActiveView,
  selectView,
  toggleViewFilter,
} from "@/stores/clipboardView";
import { registerShelfDialog } from "@/stores/shelfDialog";
import type {
  ClipboardGroupIcon as ClipboardGroupIconValue,
  ClipboardGroupInput,
  ClipboardGroupRecord,
  ClipboardRange,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { getModalApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import { isCaretInSearch } from "@/utils/typeToSearch";
import { usePinboardDropTargets } from "../../hooks/usePinboardDropTargets";
import { usePinboardOverflow } from "../../hooks/usePinboardOverflow";
import {
  buildMoreMenuGroupKey,
  parseMoreMenuGroupId,
} from "../../lib/groupNavigation";
import { resolveGroupKey } from "../../lib/shelfKeymap";
import { getViewPillKey } from "../../lib/tabOverflow";
import {
  getAdjacentView,
  getRangeShortcutTarget,
  listShelfViews,
} from "../../lib/viewNavigation";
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
import SlidingPill from "./SlidingPill";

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
  const shelfShortcuts = useShelfShortcuts();

  const [modalOpen, setModalOpen] = useState(false);
  const [modalMode, setModalMode] = useState<GroupModalMode>("create");
  const [editingGroup, setEditingGroup] = useState<ClipboardGroupRecord | null>(
    null,
  );
  const contextGroupRef = useRef<ClipboardGroupRecord | null>(null);
  const deleteGroupRef = useRef<ClipboardGroupRecord | null>(null);
  const customGroups = useClipboardGroups(handleGroupsLoaded);
  const visibleCustomGroups = customGroups.filter((record) => {
    return !record.isHidden;
  });
  const {
    committedCount,
    customGroupAnchorRef,
    pinboardListRef,
    toolbarRef,
    visibleCount,
  } = usePinboardOverflow(visibleCustomGroups);
  const { getDropClasses, getDropHandlers } = usePinboardDropTargets();
  const inlineCustomGroups = visibleCustomGroups.slice(0, visibleCount);
  const overflowCustomGroups = visibleCustomGroups.slice(visibleCount);
  const activeView = getActiveView({ groupId, range });
  const rangeShortcutTarget = getRangeShortcutTarget(activeView);
  // From the last overflow layout: while every tab is shown to be measured, the pill stays put.
  const viewPillKey = getViewPillKey(
    activeView,
    getGroupIds(visibleCustomGroups.slice(0, committedCount)),
    getGroupIds(visibleCustomGroups.slice(committedCount)),
  );
  const typePillKey = category ? `type:${category}` : null;

  /**
   * After each pinboard load, leave a pinboard that no longer exists.
   */
  function handleGroupsLoaded(groups: ClipboardGroupRecord[]) {
    ensureSelectedGroupStillExists(groups);
  }

  /**
   * A tab click shows its view (History, Favorites or a pinboard) or toggles its type, from the
   * button's data attributes.
   */
  const handleGroupClick = (event: MouseEvent<HTMLButtonElement>) => {
    const type = event.currentTarget.dataset.type;
    const value = event.currentTarget.dataset.value;
    const nextGroupId = event.currentTarget.dataset.groupId;

    if (nextGroupId) {
      togglePinboard(nextGroupId);
      return;
    }

    if (type === "range" && isRangeGroup(value)) {
      selectView({ kind: "range", range: value });
      return;
    }

    if (type === "category" && isTypeFilter(value)) {
      toggleViewFilter("category", value);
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
   * Tab bar shortcuts: Cmd/Ctrl+Q toggles Favorites, Cmd/Ctrl+←/→ and Tab / Shift+Tab step through
   * History, Favorites and the visible pinboards. A held key steps once.
   */
  const handleKeyDown = (event: KeyboardEvent) => {
    const target = event.target;
    const action = resolveGroupKey(event, {
      caretInSearch: isCaretInSearch(event),
      // Typing in a text field (note or text editor) never switches range, type or pinboard; the
      // shelf search box is the exception.
      ignoredTarget:
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLInputElement &&
          !target.dataset.allowGlobalKeyboard),
      isMac,
      rangeLetter: shelfShortcuts.toggleRange.toLowerCase(),
    });
    if (!action) return;

    event.preventDefault();

    if (action.id === "toggleRange") {
      toggleRange();
      return;
    }

    if (event.repeat) return;

    const nextView = getAdjacentView(
      listShelfViews(visibleCustomGroups),
      getActiveView(clipboardViewState),
      action.direction,
    );
    if (!nextView) return;

    selectView(nextView);
  };

  useKeyboardEvent("keydown", handleKeyDown);

  /**
   * Cmd/Ctrl+Q: Favorites goes back to History, any other view goes to Favorites. The type, app,
   * date and search filters stay.
   */
  const toggleRange = () => {
    selectView({
      kind: "range",
      range: getRangeShortcutTarget(getActiveView(clipboardViewState)),
    });
  };

  /**
   * Clicking a pinboard shows it; clicking the one on screen switches it off, back to History.
   */
  const togglePinboard = (id: string) => {
    if (clipboardViewState.groupId === id) {
      selectView({ kind: "range", range: "all" });
      return;
    }

    selectView({ groupId: id, kind: "pinboard" });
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

    togglePinboard(id);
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
      clearViewFilter("groupId");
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
          data-pill="more"
          data-tab-slot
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
          data-tab-slot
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
        selected={activeView.kind === "range" && activeView.range === value}
        showShortcutHint={rangeShortcutTarget === value}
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
        className="relative order-2 flex min-w-0 flex-1 items-center justify-center gap-1 overflow-x-clip overflow-y-visible px-2"
        data-tauri-drag-region
        ref={toolbarRef}
      >
        <SlidingPill activeKey={viewPillKey} containerRef={toolbarRef} />
        <SlidingPill activeKey={typePillKey} containerRef={toolbarRef} />
        {RANGE_GROUP_OPTIONS.map(renderRangeButton)}
        <GroupSeparator />
        {TYPE_FILTER_OPTIONS.map(renderTypeButton)}
        <GroupSeparator separatorRef={customGroupAnchorRef} />

        {inlineCustomGroups.length > 0 && (
          // Side padding and the matching negative margin leave room for the glow and the drop
          // outline, which the horizontal clip would otherwise cut off.
          <div
            className="-mx-2 flex min-w-0 shrink-0 items-center gap-1.5 overflow-x-clip overflow-y-visible px-2"
            ref={pinboardListRef}
          >
            {inlineCustomGroups.map(renderPinboardTab)}
          </div>
        )}

        {renderMoreButton()}
        {renderCreateButton()}
      </div>

      <ClipboardGroupModal
        compact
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
 * Ids of pinboard records, in order.
 */
function getGroupIds(records: ClipboardGroupRecord[]) {
  return records.map((record) => {
    return record.id;
  });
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

  clearViewFilter("groupId");
}

export default Group;
