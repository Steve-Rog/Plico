import { useLatest, useMount, useUnmount } from "ahooks";
import { useRef, useState } from "react";
import { listClipboardGroups } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import type {
  ClipboardGroupRecord,
  ClipboardUpdatedPayload,
} from "@/types/clipboard";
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
  const requestId = useRef(0);

  const loadGroups = async () => {
    const id = ++requestId.current;

    try {
      const next = await listClipboardGroups();
      if (id !== requestId.current) return;

      setGroups(next);
      onLoadedRef.current?.(next);
    } catch {
      // `listClipboardGroups` already logs and shows the localized command toast.
    }
  };

  useMount(() => {
    void loadGroups();
  });

  useUnmount(() => {
    requestId.current += 1;
  });

  const handleGroupsUpdated = () => {
    void loadGroups();
  };

  const handleImport = (event: { payload: ClipboardUpdatedPayload }) => {
    if (event.payload.imported) void loadGroups();
  };

  useTauriListen(TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED, handleGroupsUpdated);
  useTauriListen(TAURI_EVENT.CLIPBOARD_UPDATED, handleImport);

  return groups;
};
