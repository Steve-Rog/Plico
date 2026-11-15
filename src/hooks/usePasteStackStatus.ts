import { useMount } from "ahooks";
import { useState } from "react";
import { getPasteStackStatus } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import type { PasteStackStatus } from "@/types/clipboard";
import { useTauriListen } from "./useTauriListen";

const IDLE_STATUS: PasteStackStatus = { active: false, count: 0 };

/**
 * Whether a Paste Stack runs and how many items it holds: read once, then followed through
 * `paste-stack://updated`.
 */
export const usePasteStackStatus = () => {
  const [status, setStatus] = useState<PasteStackStatus>(IDLE_STATUS);

  useMount(async () => {
    try {
      setStatus(await getPasteStackStatus());
    } catch {
      // `call` already reported the reason.
    }
  });

  useTauriListen<PasteStackStatus>(TAURI_EVENT.PASTE_STACK_UPDATED, (event) => {
    setStatus(event.payload);
  });

  return status;
};
