import { useLatest, useMount } from "ahooks";
import { useState } from "react";
import { listClipboardGroups } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import type { ClipboardGroupRecord } from "@/types/clipboard";
import { useTauriListen } from "./useTauriListen";

/**
 * The custom pinboards from Rust, loaded on mount and again whenever another window or a command
 * changes them. `onLoaded` runs after each load with the fresh list.
 */
export const useClipboardGroups = (
  onLoaded?: (groups: ClipboardGroupRecord[]) => void,
) => {
  const [groups, setGroups] = useState<ClipboardGroupRecord[]>([]);
  const onLoadedRef = useLatest(onLoaded);

  const loadGroups = async () => {
    try {
      const next = await listClipboardGroups();

      setGroups(next);
      onLoadedRef.current?.(next);
    } catch {
      // `listClipboardGroups` already logs and shows the localized command toast.
    }
  };

  useMount(() => {
    void loadGroups();
  });

  const handleGroupsUpdated = () => {
    void loadGroups();
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED, handleGroupsUpdated);

  return groups;
};
